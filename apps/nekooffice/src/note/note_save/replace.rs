//! Bound-save replacement worker: preflight, history capture, replace and
//! Replaced-only confirm/prune all execute under one lease and one history guard.

use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_docs::{SaveOutcome, SaveResult};
use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplacePort, ExistingFileReplaceRequest,
};
use nekooffice_platform::save_history::{
    HistoryCaptureOutcome, HistoryCaptureRequest, HistoryConfirmOutcome, HistoryConfirmRequest,
    HistoryDiscardRequest, HistoryRootEpoch, SaveHistoryPort, StagedHistory,
};
use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, ExistingFileCheckOutcome, ExistingFileCheckPort,
    ExistingFileCheckRequest, SelectedFileTarget,
};

use super::existing::run_preflight;
use super::replace_state::{
    BoundWorkerCompleted, BoundWorkerOutcome, HistoryAftermath, bound_worker_feedback,
    history_warning,
};
use super::state::SavePhase;
use crate::note::NoteUi;

fn history_nonce() -> Option<[u8; 16]> {
    let mut nonce = [0u8; 16];
    let mut file = std::fs::File::open("/dev/urandom").ok()?;
    file.read_exact(&mut nonce).ok()?;
    Some(nonce)
}

fn captured_at_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn confirm_aftermath(
    history: &dyn SaveHistoryPort,
    epoch: HistoryRootEpoch,
    staged: StagedHistory,
    cancel: &CancelFlag,
) -> HistoryAftermath {
    match history.confirm_published(
        &HistoryConfirmRequest {
            root_epoch: epoch,
            staged,
        },
        cancel,
    ) {
        HistoryConfirmOutcome::Committed { pruned } => HistoryAftermath::Confirmed { pruned },
        HistoryConfirmOutcome::CommittedPruneDeferred => HistoryAftermath::ConfirmedPruneDeferred,
        HistoryConfirmOutcome::PendingReconcile
        | HistoryConfirmOutcome::StaleRoot
        | HistoryConfirmOutcome::Failed => HistoryAftermath::ConfirmPending,
    }
}

fn discard(history: &dyn SaveHistoryPort, epoch: HistoryRootEpoch, staged: StagedHistory) {
    let _ = history.discard_unpublished(
        &HistoryDiscardRequest {
            root_epoch: epoch,
            staged,
        },
        &CancelFlag::new(),
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_bound_worker(
    preflight: &dyn ExistingFileCheckPort,
    check_request: &ExistingFileCheckRequest,
    replace: &dyn ExistingFileReplacePort,
    target: SelectedFileTarget,
    baseline: CreatedFileBaseline,
    bytes: Vec<u8>,
    cancel: &CancelFlag,
    history: &dyn SaveHistoryPort,
    root_epoch: HistoryRootEpoch,
) -> BoundWorkerOutcome {
    let checked = run_preflight(preflight, check_request, cancel);
    if checked != ExistingFileCheckOutcome::MatchesBaseline {
        return BoundWorkerOutcome::Preflight(checked);
    }
    let candidate_fingerprint = nekooffice_platform::history_content_fingerprint(&bytes);
    let Some(nonce) = history_nonce() else {
        return BoundWorkerOutcome::HistoryCapture(HistoryCaptureOutcome::Unavailable);
    };
    let capture_request = HistoryCaptureRequest {
        root_epoch,
        target: target.clone(),
        baseline: baseline.clone(),
        candidate_fingerprint,
        attempt: check_request.attempt(),
        nonce,
        captured_at_ms: captured_at_ms(),
    };
    let staged = match history.capture_old_version(&capture_request, cancel) {
        HistoryCaptureOutcome::Staged(staged) => Some(staged),
        HistoryCaptureOutcome::Empty => None,
        other => return BoundWorkerOutcome::HistoryCapture(other),
    };
    let request =
        match ExistingFileReplaceRequest::new(target, baseline, bytes, check_request.attempt()) {
            Ok(request) => request,
            Err(error) => {
                if let Some(staged) = staged {
                    discard(history, root_epoch, staged);
                }
                return BoundWorkerOutcome::ReplaceRequest(error);
            }
        };
    let outcome = replace.replace_existing(&request, cancel);
    match outcome {
        ExistingFileReplaceOutcome::Replaced { .. } => {
            let aftermath = match staged {
                Some(staged) => confirm_aftermath(history, root_epoch, staged, cancel),
                None => HistoryAftermath::Empty,
            };
            BoundWorkerOutcome::Completed(Box::new(BoundWorkerCompleted {
                replace: outcome,
                history: aftermath,
            }))
        }
        ExistingFileReplaceOutcome::Unknown => {
            // Pending stays unchanged and protected; docs will enter Unknown lock.
            let aftermath = if staged.is_some() {
                HistoryAftermath::UnknownRetained
            } else {
                HistoryAftermath::Empty
            };
            BoundWorkerOutcome::Completed(Box::new(BoundWorkerCompleted {
                replace: outcome,
                history: aftermath,
            }))
        }
        other => {
            if let Some(staged) = staged {
                discard(history, root_epoch, staged);
            }
            BoundWorkerOutcome::Completed(Box::new(BoundWorkerCompleted {
                replace: other,
                history: HistoryAftermath::None,
            }))
        }
    }
}

impl NoteUi {
    pub(crate) fn finish_bound_save_worker(
        &self,
        attempt: u64,
        result: Result<(u64, BoundWorkerOutcome), ()>,
    ) {
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        if self.save_phase.get_untracked() != SavePhase::WorkerRunning
            || self.save_ticket.get_untracked() != Some(attempt)
        {
            return;
        }
        let Some(context) = self.bound_save_context.with(|slot| slot.clone()) else {
            return;
        };
        if context.attempt != attempt {
            return;
        }
        let (panicked, outcome) = match result {
            Ok((worker_attempt, outcome)) if worker_attempt == attempt => (false, Some(outcome)),
            Ok(_) | Err(()) => (true, None),
        };
        let context_current = self.session.with(|session| {
            session.bound_target_matches(context.open, &context.target_id, &context.baseline)
        });
        let unknown = panicked || outcome.as_ref().is_some_and(BoundWorkerOutcome::is_unknown);
        let docs_outcome = if unknown {
            // Unknown results must keep the docs reconcile lock even if the
            // tab state changed while the worker was running.
            SaveOutcome::Unknown
        } else if context_current {
            outcome
                .as_ref()
                .map_or(SaveOutcome::Failed, BoundWorkerOutcome::docs_outcome)
        } else {
            SaveOutcome::Failed
        };
        let new_baseline = if context_current && !panicked {
            outcome
                .as_ref()
                .and_then(BoundWorkerOutcome::new_baseline)
                .cloned()
        } else {
            None
        };
        let completion = self.session.with(|session| {
            session.complete_bound_replace(
                context.docs_ticket,
                docs_outcome,
                &context.baseline,
                new_baseline,
            )
        });
        self.sync();
        let mapped_result = if unknown || context_current {
            completion.result
        } else {
            SaveResult::Stale
        };
        let feedback = bound_worker_feedback(mapped_result, outcome.as_ref(), panicked);
        let warning = history_warning(outcome.as_ref(), panicked);
        self.finish_save_result(feedback);
        if let Some(warning) = warning {
            self.save_history_warning.set(Some(warning.to_owned()));
        }
    }
}
