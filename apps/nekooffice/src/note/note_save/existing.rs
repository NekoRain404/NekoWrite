//! Bound-target save start: guarded capture and the legacy read-only preflight
//! request. The worker itself first calls the old check port and only then
//! hands a matching baseline to the independent replacement port.

use std::sync::Arc;

use nekooffice_docs::{OpenId, Refusal, SaveOutcome, SaveTargetId, SaveTicket};
use nekooffice_localization::MessageId;
use nekooffice_platform::existing_file_replace::ExistingFileReplacePort;
use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, ExistingFileCheckOutcome, ExistingFileCheckPort,
    ExistingFileCheckRequest, SelectedFileTarget,
};
use nsh_core::element::blocking;
use nsh_core::prelude::*;

use super::super::note_file_lease::FileWorkerLease;
use super::super::note_session_replace::{BoundSaveBegin, BoundSaveCaptureError};
use super::replace::run_bound_worker;
use super::state::{BOUND_SAVE_NO_BASELINE, SaveDisabledReason, SaveFeedback, SavePhase};
use crate::note::NoteUi;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BoundSaveContext {
    pub(crate) open: OpenId,
    pub(crate) target_id: SaveTargetId,
    pub(crate) target: SelectedFileTarget,
    pub(crate) baseline: CreatedFileBaseline,
    pub(crate) docs_ticket: SaveTicket,
    pub(crate) attempt: u64,
}

/// Legacy read-only preflight stage, kept as the first worker call.
pub(super) fn run_preflight(
    port: &dyn ExistingFileCheckPort,
    request: &ExistingFileCheckRequest,
    cancel: &CancelFlag,
) -> ExistingFileCheckOutcome {
    port.check_existing(request, cancel)
}

pub(crate) fn bound_begin_failure(begin: BoundSaveBegin) -> Option<MessageId> {
    match begin {
        BoundSaveBegin::Started(_) => None,
        BoundSaveBegin::TargetMismatch | BoundSaveBegin::Blocked => {
            Some(MessageId::NoteSaveBoundStartFailed)
        }
        BoundSaveBegin::NoBaseline => Some(BOUND_SAVE_NO_BASELINE),
        BoundSaveBegin::TooLarge => Some(MessageId::NoteReplaceTooLarge),
        BoundSaveBegin::Refused(Refusal::IdentityExhausted) => {
            Some(MessageId::NoteReplaceTicketExhausted)
        }
        BoundSaveBegin::Refused(_) => Some(MessageId::NoteSaveBoundStartFailed),
    }
}

impl NoteUi {
    pub(crate) fn begin_bound_save(&self) {
        self.begin_bound_save_inner(false);
    }

    pub(crate) fn begin_bound_save_inner(&self, allow_trash: bool) {
        let reason = if allow_trash {
            self.save_disabled_reason_for_trash_untracked()
        } else {
            self.save_disabled_reason_untracked()
        };
        if self.view.get_untracked().active_doc.is_none() {
            return;
        }
        if let Some(reason) = reason {
            if reason == SaveDisabledReason::Trash {
                self.set_trash_busy_status();
            } else if reason == SaveDisabledReason::LeaseBusy {
                self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveBoundBusy));
            } else if reason == SaveDisabledReason::NoBaseline {
                self.finish_save_result(SaveFeedback::Error(BOUND_SAVE_NO_BASELINE));
            }
            return;
        }
        let capture = match self.session.with(|session| session.capture_bound_save()) {
            Ok(capture) => capture,
            Err(BoundSaveCaptureError::NoBaseline) => {
                self.finish_save_result(SaveFeedback::Error(BOUND_SAVE_NO_BASELINE));
                return;
            }
            Err(BoundSaveCaptureError::TooLarge) => {
                self.finish_save_result(SaveFeedback::Error(MessageId::NoteReplaceTooLarge));
                return;
            }
            Err(_) => {
                self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveBoundStartFailed));
                return;
            }
        };
        self.invalidate_rename();
        self.clear_save_result();
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveBoundBusy));
            return;
        };
        let Some(history_guard) = self.history_access.get().acquire() else {
            self.finish_save_result(SaveFeedback::Error(
                MessageId::NoteReplaceHistoryUnavailable,
            ));
            return;
        };
        let begin = self
            .session
            .with(|session| session.begin_bound_save(&capture));
        let ticket = match begin {
            BoundSaveBegin::Started(ticket) => ticket,
            other => {
                if let Some(message) = bound_begin_failure(other) {
                    self.finish_save_result(SaveFeedback::Error(message));
                }
                return;
            }
        };
        let attempt = ticket.number;
        let request = match ExistingFileCheckRequest::new(
            capture.target.clone(),
            capture.baseline.clone(),
            attempt,
        ) {
            Ok(request) => request,
            Err(_) => {
                let _ = self
                    .session
                    .with(|session| session.complete_bound_save(ticket, SaveOutcome::Failed));
                self.sync();
                self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveBoundStartFailed));
                return;
            }
        };
        let cancel = CancelFlag::new();
        self.save_ticket.set(Some(attempt));
        self.save_docs_ticket.with(|slot| *slot = None);
        self.save_context.with(|slot| *slot = None);
        self.bound_save_context.with(|slot| {
            *slot = Some(BoundSaveContext {
                open: capture.open,
                target_id: capture.target_id.clone(),
                target: capture.target.clone(),
                baseline: capture.baseline.clone(),
                docs_ticket: ticket,
                attempt,
            })
        });
        self.save_cancel.with(|slot| *slot = Some(cancel.clone()));
        self.clear_save_feedback();
        self.save_phase.set(SavePhase::WorkerRunning);
        let preflight: Arc<dyn ExistingFileCheckPort> = self.existing_file.get();
        let replace: Arc<dyn ExistingFileReplacePort> = self.existing_file_replace.get();
        let target = capture.target;
        let baseline = capture.baseline;
        let bytes = capture.bytes;
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = run_bound_worker(
                preflight.as_ref(),
                &request,
                replace.as_ref(),
                target,
                baseline,
                bytes,
                &cancel,
                history_guard.port(),
                history_guard.root_epoch(),
            );
            (attempt, outcome)
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = match worker.await {
                    Ok((worker_attempt, outcome)) => Ok((worker_attempt, outcome)),
                    Err(_) => Err(()),
                };
                note.finish_bound_save_worker(attempt, result);
            });
        });
    }
}

#[cfg(test)]
#[path = "existing_tests.rs"]
mod tests;
