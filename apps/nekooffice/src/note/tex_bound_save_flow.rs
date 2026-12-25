//! UI orchestration for bound TeX overwrite. It shares the save lease/phase
//! with Note but never opens a dialog, renames, rebinds or writes history.

use std::sync::Arc;

use nekooffice_docs::{Refusal, SaveOutcome, SaveResult};
use nekooffice_localization::MessageId;
use nekooffice_platform::existing_file_replace::ExistingFileReplacePort;
use nekooffice_platform::{CancelFlag, ExistingFileCheckPort, ExistingFileCheckRequest};
use nsh_core::element::blocking;
use nsh_core::prelude::*;

use super::note_file_lease::FileWorkerLease;
use super::note_session_replace::{BoundSaveBegin, BoundSaveCaptureError};
use super::note_session_tex_bound_save::TexBoundSaveCapture;
use super::tex_bound_save::{TexBoundWorkerOutcome, run_tex_bound_worker, tex_bound_feedback};
use super::tex_save::{TexSaveControlState, TexSaveFeedback};
use super::{BoundSaveContext, NoteUi, SavePhase};

impl NoteUi {
    pub(crate) fn begin_tex_bound_save(&self) {
        if self.tex_save_control_state_inner(true) != TexSaveControlState::Available {
            return;
        }
        self.invalidate_rename();
        self.clear_save_result();
        let capture = match self
            .session
            .with(|session| session.capture_active_tex_bound_save())
        {
            Ok(capture) => capture,
            Err(error) => {
                self.finish_tex_bound_capture_failure(error);
                return;
            }
        };
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.finish_tex_bound_lease_failure();
            return;
        };
        let begin = self
            .session
            .with(|session| session.begin_tex_bound_save(&capture));
        let ticket = match begin {
            BoundSaveBegin::Started(ticket) => ticket,
            other => {
                drop(lease);
                self.finish_tex_bound_begin_failure(other);
                return;
            }
        };
        let attempt = ticket.number;
        let TexBoundSaveCapture {
            open,
            target_id,
            target,
            baseline,
            revision: _,
            owner: _,
            bytes,
        } = capture;
        let request = match ExistingFileCheckRequest::new(target.clone(), baseline.clone(), attempt)
        {
            Ok(request) => request,
            Err(_) => {
                let _ = self.session.with(|session| {
                    session.complete_tex_bound_save(ticket, SaveOutcome::Failed, &baseline, None)
                });
                self.sync();
                self.finish_tex_save_result(TexSaveFeedback::Error(
                    MessageId::TexSaveReplaceNotStarted,
                ));
                return;
            }
        };
        self.save_ticket.set(Some(attempt));
        self.save_docs_ticket.with(|slot| *slot = None);
        self.save_context.with(|slot| *slot = None);
        self.tex_save_context.with(|slot| *slot = None);
        self.bound_save_context.with(|slot| {
            *slot = Some(BoundSaveContext {
                open,
                target_id,
                target: target.clone(),
                baseline: baseline.clone(),
                docs_ticket: ticket,
                attempt,
            })
        });
        let cancel = CancelFlag::new();
        self.save_cancel.with(|slot| *slot = Some(cancel.clone()));
        self.clear_save_feedback();
        self.save_phase.set(SavePhase::WorkerRunning);
        let preflight: Arc<dyn ExistingFileCheckPort> = self.existing_file.get();
        let replace: Arc<dyn ExistingFileReplacePort> = self.existing_file_replace.get();
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = run_tex_bound_worker(
                preflight.as_ref(),
                &request,
                replace.as_ref(),
                target,
                baseline,
                bytes,
                &cancel,
            );
            (attempt, outcome)
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = worker.await.map_err(|_| ());
                note.finish_tex_bound_save_worker(attempt, result);
            });
        });
    }

    fn finish_tex_bound_lease_failure(&self) {
        // Never clobber another operation that became pending after the state
        // check; otherwise report the blocked start without a ticket.
        if !self.save_pending_untracked() {
            self.finish_tex_save_result(TexSaveFeedback::Error(MessageId::TexSaveBlocked));
        }
    }

    fn finish_tex_bound_capture_failure(&self, error: BoundSaveCaptureError) {
        let feedback = match error {
            BoundSaveCaptureError::NoActiveDocument | BoundSaveCaptureError::TargetMismatch => {
                Some(TexSaveFeedback::Error(MessageId::TexSaveReplaceNotStarted))
            }
            BoundSaveCaptureError::Reconciling => None,
            BoundSaveCaptureError::PromptActive | BoundSaveCaptureError::InputPending => {
                Some(TexSaveFeedback::Error(MessageId::TexSaveBlocked))
            }
            BoundSaveCaptureError::NotDirty => None,
            BoundSaveCaptureError::NoBaseline => {
                Some(TexSaveFeedback::Error(MessageId::TexSaveNoBaseline))
            }
            BoundSaveCaptureError::TooLarge => {
                Some(TexSaveFeedback::Error(MessageId::TexSaveTooLarge))
            }
        };
        if let Some(feedback) = feedback {
            self.finish_tex_save_result(feedback);
        }
    }

    fn finish_tex_bound_begin_failure(&self, begin: BoundSaveBegin) {
        let feedback = match begin {
            BoundSaveBegin::Started(_) => None,
            BoundSaveBegin::TargetMismatch => {
                Some(TexSaveFeedback::Error(MessageId::TexSaveReplaceNotStarted))
            }
            BoundSaveBegin::NoBaseline => {
                Some(TexSaveFeedback::Error(MessageId::TexSaveNoBaseline))
            }
            BoundSaveBegin::TooLarge => Some(TexSaveFeedback::Error(MessageId::TexSaveTooLarge)),
            BoundSaveBegin::Blocked => Some(TexSaveFeedback::Error(MessageId::TexSaveBlocked)),
            BoundSaveBegin::Refused(Refusal::InputPending(_)) => {
                Some(TexSaveFeedback::Error(MessageId::TexSaveBlocked))
            }
            BoundSaveBegin::Refused(Refusal::NotDirty(_))
            | BoundSaveBegin::Refused(Refusal::Reconciling(_)) => None,
            BoundSaveBegin::Refused(_) => {
                Some(TexSaveFeedback::Error(MessageId::TexSaveReplaceNotStarted))
            }
        };
        if let Some(feedback) = feedback {
            self.finish_tex_save_result(feedback);
        }
    }

    pub(super) fn finish_tex_bound_save_worker(
        &self,
        attempt: u64,
        result: Result<(u64, TexBoundWorkerOutcome), ()>,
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
        if context.attempt != attempt || context.docs_ticket.number != attempt {
            return;
        }
        let (panicked, outcome) = match result {
            Ok((worker_attempt, outcome)) if worker_attempt == attempt => (false, Some(outcome)),
            Ok(_) | Err(()) => (true, None),
        };
        let context_current = self.session.with(|session| {
            session.tex_bound_target_matches(&context.docs_ticket, &context.baseline)
        });
        let unknown = panicked
            || outcome
                .as_ref()
                .is_some_and(TexBoundWorkerOutcome::is_unknown);
        let docs_outcome = if unknown {
            // Preserve the fail-closed reconcile lock even if the tab changed
            // while the worker was running.
            SaveOutcome::Unknown
        } else if context_current {
            outcome
                .as_ref()
                .map_or(SaveOutcome::Failed, TexBoundWorkerOutcome::docs_outcome)
        } else {
            SaveOutcome::Failed
        };
        let new_baseline = if context_current && !panicked {
            outcome
                .as_ref()
                .and_then(TexBoundWorkerOutcome::new_baseline)
                .cloned()
        } else {
            None
        };
        let completion = self.session.with(|session| {
            session.complete_tex_bound_save(
                context.docs_ticket.clone(),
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
        let feedback = tex_bound_feedback(mapped_result, outcome.as_ref(), panicked);
        self.finish_tex_save_result(feedback);
    }
}

#[cfg(test)]
#[path = "tex_bound_save_flow_guard.rs"]
mod tests;
