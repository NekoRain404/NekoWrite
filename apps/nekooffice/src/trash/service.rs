//! Consumer-guarded operations; the platform port owns ordering, durability
//! and the single-worker recovery barrier. UI workers hold the shared file
//! lease and report structured localization messages.

use std::time::Duration;

use nekooffice_localization::MessageId;
use nekooffice_platform::CancelFlag;
use nekooffice_platform::SelectedFileTarget;
use nekooffice_platform::trash::{
    TrashCaptureOutcome, TrashCaptureRequest, TrashDeleteOutcome, TrashEntryInfo, TrashListOutcome,
    TrashRecoverOutcome, TrashRefusal, TrashRestoreOutcome, TrashRetireOutcome, TrashState,
};

use super::copy::TrashMessage;
use crate::startup_migration::root_session::TrashGuard;

const RECONCILE_RETRY: Duration = Duration::from_millis(10);

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TrashOperation {
    Listed(Vec<TrashEntryInfo>),
    Restored,
    Deleted,
    Refused(TrashMessage),
}

pub(crate) fn restore_guarded(
    guard: &dyn TrashGuard,
    entry_id: &str,
    display_name: &str,
) -> TrashOperation {
    match guard
        .port()
        .restore(entry_id, guard.root_epoch(), &CancelFlag::new())
    {
        TrashRestoreOutcome::Restored { .. } => TrashOperation::Restored,
        TrashRestoreOutcome::Refused(TrashRefusal::Exists) => TrashOperation::Refused(
            TrashMessage::with(MessageId::TrashRestoreOccupied, display_name),
        ),
        TrashRestoreOutcome::Refused(_) => {
            TrashOperation::Refused(TrashMessage::plain(MessageId::TrashRestoreFailed))
        }
        TrashRestoreOutcome::NeedsAttention(_) => {
            TrashOperation::Refused(TrashMessage::plain(MessageId::TrashRestoreNeedsAttention))
        }
        TrashRestoreOutcome::Unknown => {
            TrashOperation::Refused(TrashMessage::plain(MessageId::TrashCheckingRestore))
        }
    }
}

pub(crate) fn permanent_delete_guarded(
    guard: &dyn TrashGuard,
    entry_id: &str,
    display_name: &str,
) -> TrashOperation {
    match guard
        .port()
        .delete_permanently(entry_id, guard.root_epoch(), &CancelFlag::new())
    {
        TrashDeleteOutcome::Deleted { .. } => TrashOperation::Deleted,
        TrashDeleteOutcome::Refused(_) => TrashOperation::Refused(TrashMessage::with(
            MessageId::TrashDeleteFailed,
            display_name,
        )),
        TrashDeleteOutcome::NeedsAttention(_) => {
            TrashOperation::Refused(TrashMessage::plain(MessageId::TrashDeleteNeedsAttention))
        }
        TrashDeleteOutcome::Unknown => TrashOperation::Refused(TrashMessage::with(
            MessageId::TrashDeleteFailed,
            display_name,
        )),
    }
}

pub(crate) fn list_guarded(guard: &dyn TrashGuard) -> TrashOperation {
    match guard.port().list(guard.root_epoch()) {
        TrashListOutcome::Listed(entries) => TrashOperation::Listed(entries),
        TrashListOutcome::Refused(_) => {
            TrashOperation::Refused(TrashMessage::plain(MessageId::TrashListFailed))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MoveWorkerResult {
    Moved,
    Failed(TrashMessage),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MoveStage {
    Done(MoveWorkerResult),
    Reconcile { entry_id: String, name: String },
}

/// Maximum recovery/list attempts for a transient unknown result. After this
/// bound the move is a determinate NeedsAttention error so the reservation
/// and root guard are released instead of sleeping forever.
pub(crate) const RECONCILE_MAX_ATTEMPTS: usize = 8;

/// Capture and retire one move attempt. It deliberately stops at the first
/// unknown result so the UI can show Checking before the blocking reconcile
/// worker takes over.
pub(crate) fn move_once_guarded(
    guard: &dyn TrashGuard,
    target: SelectedFileTarget,
    document_id: Option<String>,
) -> MoveStage {
    let cancel = CancelFlag::new();
    let display_name = target.leaf_str().to_owned();
    let captured = match guard.port().capture(
        TrashCaptureRequest {
            root_epoch: guard.root_epoch(),
            target,
            document_id,
        },
        &cancel,
    ) {
        TrashCaptureOutcome::Captured(captured) => captured,
        TrashCaptureOutcome::Refused(TrashRefusal::OutsideRoot) => {
            return MoveStage::Done(MoveWorkerResult::Failed(TrashMessage::plain(
                MessageId::TrashMoveUnavailableOutsideRoot,
            )));
        }
        TrashCaptureOutcome::Refused(TrashRefusal::StaleRoot) => {
            return MoveStage::Done(MoveWorkerResult::Failed(TrashMessage::plain(
                MessageId::TrashMoveRootChanged,
            )));
        }
        TrashCaptureOutcome::Refused(_) => {
            return MoveStage::Done(MoveWorkerResult::Failed(TrashMessage::plain(
                MessageId::TrashMoveFailedNothingChanged,
            )));
        }
        TrashCaptureOutcome::Unknown(unknown) => {
            return MoveStage::Reconcile {
                entry_id: unknown.entry_id,
                name: display_name,
            };
        }
    };
    let entry_id = captured.entry_id().to_owned();
    match guard.port().retire(captured, &cancel) {
        TrashRetireOutcome::Retired => MoveStage::Done(MoveWorkerResult::Moved),
        TrashRetireOutcome::AbortedSourceKept => MoveStage::Done(MoveWorkerResult::Failed(
            TrashMessage::plain(MessageId::TrashSourceChanged),
        )),
        TrashRetireOutcome::NeedsAttention(_) => MoveStage::Done(MoveWorkerResult::Failed(
            TrashMessage::plain(MessageId::TrashMoveNeedsAttention),
        )),
        TrashRetireOutcome::Refused(TrashRefusal::StaleRoot) => MoveStage::Done(
            MoveWorkerResult::Failed(TrashMessage::plain(MessageId::TrashMoveRootChanged)),
        ),
        TrashRetireOutcome::Refused(_) => MoveStage::Done(MoveWorkerResult::Failed(
            TrashMessage::plain(MessageId::TrashMoveFailedNothingChanged),
        )),
        TrashRetireOutcome::Unknown => MoveStage::Reconcile {
            entry_id,
            name: display_name,
        },
    }
}

fn needs_attention(reason: Option<String>) -> MoveWorkerResult {
    MoveWorkerResult::Failed(match reason {
        Some(reason) if !reason.is_empty() => {
            TrashMessage::with(MessageId::TrashNeedsAttentionReason, reason)
        }
        _ => TrashMessage::plain(MessageId::TrashMoveNeedsAttention),
    })
}

/// Wait for the recovery routine to decide whether this exact entry identity
/// was retired. Display names are intentionally ignored because an older
/// retired entry can share the same file name. NeedsAttention is determinate
/// and returns immediately with its recorded reason; transient refusals are
/// retried only up to `RECONCILE_MAX_ATTEMPTS`.
pub(crate) fn reconcile_guarded(guard: &dyn TrashGuard, entry_id: String) -> MoveWorkerResult {
    reconcile_with_guard(guard, &entry_id)
}

fn reconcile_with_guard(guard: &dyn TrashGuard, entry_id: &str) -> MoveWorkerResult {
    let epoch = guard.root_epoch();
    for attempt in 0..RECONCILE_MAX_ATTEMPTS {
        let last_attempt = attempt + 1 == RECONCILE_MAX_ATTEMPTS;
        let attention_sweep = match guard.port().recover(epoch) {
            TrashRecoverOutcome::Refused(TrashRefusal::StaleRoot) => {
                return MoveWorkerResult::Failed(TrashMessage::plain(
                    MessageId::TrashMoveRootChanged,
                ));
            }
            TrashRecoverOutcome::Recovered => false,
            TrashRecoverOutcome::NeedsAttention => true,
            TrashRecoverOutcome::Refused(_) | TrashRecoverOutcome::Unknown => {
                if last_attempt {
                    return needs_attention(None);
                }
                std::thread::sleep(RECONCILE_RETRY);
                continue;
            }
        };
        match guard.port().list(epoch) {
            TrashListOutcome::Listed(entries) => {
                match entries.iter().find(|entry| entry.id == entry_id) {
                    Some(entry) if entry.state == TrashState::Retired => {
                        return MoveWorkerResult::Moved;
                    }
                    Some(entry) if entry.state == TrashState::NeedsAttention => {
                        return needs_attention(entry.attention.clone());
                    }
                    Some(entry)
                        if matches!(
                            entry.state,
                            TrashState::RetireIntent
                                | TrashState::RetireMismatch
                                | TrashState::Captured
                        ) =>
                    {
                        if last_attempt {
                            return needs_attention(entry.attention.clone());
                        }
                        std::thread::sleep(RECONCILE_RETRY);
                    }
                    Some(_) => {
                        return MoveWorkerResult::Failed(TrashMessage::plain(
                            MessageId::TrashMoveFailedNothingChanged,
                        ));
                    }
                    None if attention_sweep => return needs_attention(None),
                    None => {
                        return MoveWorkerResult::Failed(TrashMessage::plain(
                            MessageId::TrashMoveFailedNothingChanged,
                        ));
                    }
                }
            }
            TrashListOutcome::Refused(TrashRefusal::StaleRoot) => {
                return MoveWorkerResult::Failed(TrashMessage::plain(
                    MessageId::TrashMoveRootChanged,
                ));
            }
            TrashListOutcome::Refused(_) => {
                if last_attempt || attention_sweep {
                    return needs_attention(None);
                }
                std::thread::sleep(RECONCILE_RETRY);
            }
        }
    }
    needs_attention(None)
}
