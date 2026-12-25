//! UI orchestration for create-only TeX first save. One shared save phase and
//! file lease keep Note and TeX writes mutually exclusive.

use std::sync::Arc;

use nekooffice_docs::{SaveOutcome, SaveResult};
use nekooffice_localization::MessageId;
use nekooffice_platform::{
    CancelFlag, SelectedFilePort, SelectedFileTarget, SelectedFileWriteOutcome,
    SelectedFileWriteRequest,
};
use nsh_core::element::{blocking, pick_save_path};
use nsh_core::prelude::*;

use super::NoteUi;
use super::SavePhase;
use super::note_file_lease::FileWorkerLease;
use super::tex_save::{
    TexSaveContext, TexSaveControlState, TexSaveFeedback, tex_first_save_target_id,
    tex_save_bytes_within_limit, tex_save_dialog, tex_save_feedback, tex_save_request_error,
    tex_save_target_error,
};

impl NoteUi {
    pub(crate) fn tex_save_shortcut(&self) {
        self.begin_tex_save();
    }

    pub(crate) fn begin_tex_save(&self) {
        if self.tex_save_control_state_inner(true) != TexSaveControlState::Available {
            return;
        }
        if self
            .view
            .get_untracked()
            .active_tex
            .as_ref()
            .is_some_and(|active| active.target_bound)
        {
            self.begin_tex_bound_save();
            return;
        }
        self.invalidate_rename();
        self.clear_save_result();
        let captured = match self
            .session
            .with(|session| session.capture_active_tex_save())
        {
            Ok(captured) => captured,
            Err(_) => return,
        };
        let Some(display) = self
            .session
            .with(|session| session.display_for(captured.open))
        else {
            return;
        };
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.finish_tex_save_result(TexSaveFeedback::Error(MessageId::TexSaveNotStarted));
            return;
        };
        self.open_ticket.set(ticket);
        self.save_ticket.set(Some(ticket));
        self.save_docs_ticket.with(|slot| *slot = None);
        self.save_cancel.with(|slot| *slot = None);
        self.clear_save_feedback();
        self.tex_save_context.with(|slot| {
            *slot = Some(TexSaveContext {
                ticket,
                display,
                captured,
                target: None,
                invalidated: false,
            })
        });
        self.save_phase.set(SavePhase::DialogPending);
        let answer = pick_save_path(tex_save_dialog());
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = answer.await;
                note.finish_tex_save_dialog(ticket, result);
            });
        });
    }

    fn tex_save_dialog_current(&self, ticket: u64) -> bool {
        self.open_ticket.get_untracked() == ticket
            && self.save_ticket.get_untracked() == Some(ticket)
            && self.save_phase.get_untracked() == SavePhase::DialogPending
            && self.tex_save_context.with(|slot| {
                slot.as_ref()
                    .is_some_and(|context| context.ticket == ticket)
            })
    }

    pub(crate) fn finish_tex_save_dialog(
        &self,
        ticket: u64,
        result: Result<Option<std::path::PathBuf>, String>,
    ) {
        if !self.tex_save_dialog_current(ticket) {
            return;
        }
        let Some(context) = self.tex_save_context.with(|slot| slot.clone()) else {
            return;
        };
        if context.ticket != ticket {
            return;
        }
        if context.invalidated {
            self.finish_tex_save_result(TexSaveFeedback::Error(MessageId::TexSaveNotStarted));
            return;
        }
        let state_current = !self.panel_open.get_untracked()
            && !self.open_pending.get_untracked()
            && !self.save_copy_pending_untracked()
            && !self.trash_reservation_active()
            && self
                .session
                .with(|session| session.tex_save_dialog_current(&context.captured));
        if !state_current {
            self.finish_tex_save_result(TexSaveFeedback::Error(MessageId::TexSaveNotStarted));
            return;
        }
        let path = match result {
            Ok(Some(path)) => path,
            Ok(None) => {
                self.finish_tex_save_result(TexSaveFeedback::Status(MessageId::TexSaveCancelled));
                return;
            }
            Err(_) => {
                self.finish_tex_save_result(TexSaveFeedback::Error(MessageId::TexSaveNotStarted));
                return;
            }
        };
        let target = match SelectedFileTarget::new_tex(path.into_os_string()) {
            Ok(target) => target,
            Err(error) => {
                let id = tex_save_target_error(error);
                self.finish_tex_save_result(TexSaveFeedback::Error(id));
                return;
            }
        };
        if !tex_save_bytes_within_limit(&context.captured.bytes) {
            self.finish_tex_save_result(TexSaveFeedback::Error(MessageId::TexSaveNotCreated));
            return;
        }
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.finish_tex_save_result(TexSaveFeedback::Error(MessageId::TexSaveNotStarted));
            return;
        };
        let target_id = tex_first_save_target_id(ticket);
        let start = self.session.with(|session| {
            session.begin_tex_first_save(
                context.captured.open,
                context.captured.revision,
                target_id,
            )
        });
        let docs_ticket = match start {
            super::note_session_save::FirstSaveStart::Started { ticket, .. } => ticket,
            _ => {
                self.finish_tex_save_result(TexSaveFeedback::Error(MessageId::TexSaveNotStarted));
                return;
            }
        };
        let request = match SelectedFileWriteRequest::new(
            target.clone(),
            context.captured.bytes.clone(),
            ticket,
        ) {
            Ok(request) => request,
            Err(error) => {
                let _ = self.session.with(|session| {
                    session.complete_tex_first_save(docs_ticket, SaveOutcome::Failed)
                });
                self.sync();
                self.finish_tex_save_result(tex_save_request_error(error));
                return;
            }
        };
        self.tex_save_context.with(|slot| {
            if let Some(current) = slot.as_mut() {
                current.target = Some(target.clone());
            }
        });
        self.save_docs_ticket.with(|slot| *slot = Some(docs_ticket));
        let cancel = CancelFlag::new();
        self.save_cancel.with(|slot| *slot = Some(cancel.clone()));
        self.clear_save_feedback();
        self.save_phase.set(SavePhase::WorkerRunning);
        let port: Arc<dyn SelectedFilePort> = self.selected_file.get();
        let worker = blocking(move || {
            let _lease = lease;
            let creation = port.write_new_file_with_baseline(&request, &cancel);
            (ticket, creation)
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = worker.await.map_err(|_| ());
                note.finish_tex_save_worker(ticket, result);
            });
        });
    }

    fn finish_tex_save_worker(
        &self,
        ticket: u64,
        result: Result<(u64, nekooffice_platform::SelectedFileCreation), ()>,
    ) {
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        if self.open_ticket.get_untracked() != ticket
            || self.save_ticket.get_untracked() != Some(ticket)
            || self.save_phase.get_untracked() != SavePhase::WorkerRunning
        {
            return;
        }
        let Some(context) = self.tex_save_context.with(|slot| slot.clone()) else {
            return;
        };
        if context.ticket != ticket {
            return;
        }
        let Some(docs_ticket) = self.save_docs_ticket.with(|slot| slot.clone()) else {
            return;
        };
        let (outcome, port_outcome, baseline_for_bound, panicked) = match &result {
            Ok((worker_ticket, creation)) if *worker_ticket == ticket => {
                if let Some(baseline) = creation.created_baseline().cloned() {
                    (
                        SaveOutcome::Saved,
                        Some(SelectedFileWriteOutcome::Created),
                        Some(baseline),
                        false,
                    )
                } else if let Some(port_outcome) = creation.not_created_outcome() {
                    match port_outcome {
                        SelectedFileWriteOutcome::Unconfirmed => (
                            SaveOutcome::Unknown,
                            Some(SelectedFileWriteOutcome::Unconfirmed),
                            None,
                            false,
                        ),
                        SelectedFileWriteOutcome::Cancelled => (
                            SaveOutcome::Cancelled,
                            Some(SelectedFileWriteOutcome::Cancelled),
                            None,
                            false,
                        ),
                        other => (SaveOutcome::Failed, Some(other), None, false),
                    }
                } else {
                    (SaveOutcome::Unknown, None, None, true)
                }
            }
            Ok(_) | Err(()) => (SaveOutcome::Unknown, None, None, true),
        };
        let completion = self
            .session
            .with(|session| session.complete_tex_first_save(docs_ticket, outcome));
        if let Some(target) = context.target {
            let target_id = tex_first_save_target_id(ticket);
            match completion.result {
                SaveResult::Clean | SaveResult::StillDirty => {
                    if let Some(baseline) = baseline_for_bound {
                        let _ = self.session.with(|session| {
                            session.record_tex_bound_target(
                                context.captured.open,
                                target_id,
                                target,
                                Some(baseline),
                            )
                        });
                    }
                }
                SaveResult::Unknown => {
                    let _ = self.session.with(|session| {
                        session.record_tex_bound_target(
                            context.captured.open,
                            target_id,
                            target,
                            None,
                        )
                    });
                }
                SaveResult::Failed | SaveResult::Cancelled | SaveResult::Stale => {}
            }
        }
        self.sync();
        let feedback = tex_save_feedback(completion.result, port_outcome, panicked);
        self.finish_tex_save_result(feedback);
    }
}

#[cfg(test)]
#[path = "tex_save_flow_guard.rs"]
mod tests;
