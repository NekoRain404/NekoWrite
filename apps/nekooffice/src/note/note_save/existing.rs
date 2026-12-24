//! Bound-target save: read-only existing-file precheck, never overwrites.

use std::sync::Arc;

use nekooffice_docs::{OpenId, Refusal, SaveOutcome, SaveResult, SaveTargetId, SaveTicket};
use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, ExistingFileCheckOutcome, ExistingFileCheckPort,
    ExistingFileCheckRequest, SelectedFileTarget,
};
use nsh_core::element::blocking;
use nsh_core::prelude::*;

use super::super::note_file_lease::FileWorkerLease;
use super::super::note_session_save::{BoundSaveBegin, BoundSaveCaptureError};
use super::state::{
    BOUND_SAVE_BUSY, BOUND_SAVE_NO_BASELINE, BOUND_SAVE_START_FAILED, SAVE_TICKET_EXHAUSTED_TEXT,
    SaveFeedback, SavePhase, bound_docs_outcome, bound_worker_feedback,
};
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

pub(crate) fn bound_begin_failure(begin: BoundSaveBegin) -> Option<&'static str> {
    match begin {
        BoundSaveBegin::Started(_) => None,
        BoundSaveBegin::TargetMismatch | BoundSaveBegin::Blocked => Some(BOUND_SAVE_START_FAILED),
        BoundSaveBegin::NoBaseline => Some(BOUND_SAVE_NO_BASELINE),
        BoundSaveBegin::Refused(Refusal::IdentityExhausted) => Some(SAVE_TICKET_EXHAUSTED_TEXT),
        BoundSaveBegin::Refused(_) => Some(BOUND_SAVE_START_FAILED),
    }
}

impl NoteUi {
    pub(crate) fn begin_bound_save(&self) {
        let capture = match self.session.with(|session| session.capture_bound_save()) {
            Ok(capture) => capture,
            Err(BoundSaveCaptureError::NoBaseline) => {
                self.finish_save_result(SaveFeedback::Error(BOUND_SAVE_NO_BASELINE));
                return;
            }
            Err(_) => {
                self.finish_save_result(SaveFeedback::Error(BOUND_SAVE_START_FAILED));
                return;
            }
        };
        self.invalidate_rename();
        self.clear_save_result();
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.finish_save_result(SaveFeedback::Error(BOUND_SAVE_BUSY));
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
                self.finish_save_result(SaveFeedback::Error(BOUND_SAVE_START_FAILED));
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
                target_id: capture.target_id,
                target: capture.target,
                baseline: capture.baseline,
                docs_ticket: ticket,
                attempt,
            })
        });
        self.save_cancel.with(|slot| *slot = Some(cancel.clone()));
        self.clear_save_feedback();
        self.save_phase.set(SavePhase::Checking);
        let port: Arc<dyn ExistingFileCheckPort> = self.existing_file.get();
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = port.check_existing(&request, &cancel);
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

    pub(crate) fn finish_bound_save_worker(
        &self,
        attempt: u64,
        result: Result<(u64, ExistingFileCheckOutcome), ()>,
    ) {
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        if self.save_phase.get_untracked() != SavePhase::Checking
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
        let (panicked, outcome) = match &result {
            Ok((worker_attempt, outcome)) if *worker_attempt == attempt => (false, Some(*outcome)),
            Ok(_) | Err(()) => (true, None),
        };
        let context_current = self.session.with(|session| {
            session.bound_target_matches(context.open, &context.target_id, &context.baseline)
        });
        let docs_outcome = if context_current {
            outcome
                .map(bound_docs_outcome)
                .unwrap_or(SaveOutcome::Failed)
        } else {
            SaveOutcome::Failed
        };
        let completion = self
            .session
            .with(|session| session.complete_bound_save(context.docs_ticket, docs_outcome));
        self.sync();
        let mapped_result = if context_current {
            completion.result
        } else {
            SaveResult::Stale
        };
        let feedback = bound_worker_feedback(mapped_result, outcome, panicked);
        self.finish_save_result(feedback);
    }
}

#[cfg(test)]
#[path = "existing_tests.rs"]
mod tests;
