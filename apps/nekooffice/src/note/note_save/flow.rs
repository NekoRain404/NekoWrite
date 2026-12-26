//! Create-only first-save flow: dialog guard, docs ticket, worker and result.

use std::path::PathBuf;
use std::sync::Arc;

use nekooffice_docs::{Refusal, SaveOutcome, SaveResult};
use nekooffice_localization::{Message, MessageId};
use nekooffice_platform::{
    CancelFlag, SelectedFileCreation, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteOutcome, SelectedFileWriteRequest,
};
use nsh_core::element::{blocking, pick_save_path};
use nsh_core::prelude::*;

use super::super::note_file_lease::FileWorkerLease;
use super::super::note_session_save::FirstSaveStart;
use super::state::{
    BOUND_SAVE_NO_BASELINE, SaveContext, SaveDisabledReason, SaveFeedback, SavePhase,
    first_save_target_id, save_bytes_within_limit, save_extension_matches, save_file_dialog,
    save_request_error, save_target_error, save_worker_feedback,
};
use crate::note::{CloseBlocked, NoteUi};
use crate::selector::text_for;

impl NoteUi {
    /// Shared close-tab / window-close gate while a save-like operation is
    /// pending (Note/TeX save, TeX copy or Writer copy). A blocked request
    /// during the native dialog invalidates that dialog's late answer so it
    /// becomes STATE_CHANGED with zero writes; a running worker is never
    /// invalidated (its ticket must still settle).
    pub(crate) fn save_close_blocked(&self) -> bool {
        if self.trash_reservation_active() {
            self.set_trash_busy_status();
            return true;
        }
        if !self.save_pending_untracked() {
            return false;
        }
        if self.save_phase.get_untracked() == SavePhase::DialogPending {
            self.save_context.with(|slot| {
                if let Some(context) = slot.as_mut() {
                    context.invalidated = true;
                }
            });
            self.tex_save_context.with(|slot| {
                if let Some(context) = slot.as_mut() {
                    context.invalidated = true;
                }
            });
        }
        self.invalidate_tex_copy_dialog();
        self.invalidate_writer_copy_dialog();
        self.close_blocked.set(Some(CloseBlocked::SaveInFlight));
        true
    }

    pub(crate) fn save_shortcut(&self) {
        if let Some(reason) = self.save_disabled_reason_untracked() {
            if reason == SaveDisabledReason::Trash {
                self.set_trash_busy_status();
            } else {
                self.status.set(Some(text_for(
                    &self.locale_snapshot.get_untracked(),
                    Message::new(reason.message()),
                )));
            }
            return;
        }
        if self.view.get_untracked().active_doc.is_none() {
            return;
        }
        self.begin_save();
    }

    pub(crate) fn begin_save(&self) {
        self.begin_save_inner(false);
    }

    pub(crate) fn begin_save_inner(&self, allow_trash: bool) {
        // `allow_trash` excludes only the recycle-bin reservation's own
        // disabled reason; prompt/save/open/copy/reconcile/lease/IME gates
        // still apply unconditionally.
        let reason = if allow_trash {
            self.save_disabled_reason_for_trash_untracked()
        } else {
            self.save_disabled_reason_untracked()
        };
        if self.view.get_untracked().active_doc.is_none() {
            return;
        }
        if let Some(reason) = reason {
            if reason == SaveDisabledReason::NoBaseline {
                self.finish_save_result(SaveFeedback::Error(BOUND_SAVE_NO_BASELINE));
            } else if reason == SaveDisabledReason::Trash {
                self.set_trash_busy_status();
            } else if allow_trash {
                self.status.set(Some(text_for(
                    &self.locale_snapshot.get_untracked(),
                    Message::new(reason.message()),
                )));
            }
            return;
        }
        if self
            .view
            .get_untracked()
            .active_doc
            .as_ref()
            .is_some_and(|doc| doc.target_bound)
        {
            if allow_trash {
                self.begin_bound_save_inner(true);
            } else {
                self.begin_bound_save();
            }
            return;
        }
        self.invalidate_rename();
        self.clear_save_result();
        let captured = match self.session.with(|session| session.capture_active_save()) {
            Ok(captured) => captured,
            Err(_) => return,
        };
        let display = self
            .session
            .with(|session| session.tab_display(captured.open))
            .unwrap_or(0);
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveTicketExhausted));
            return;
        };
        let kind = captured.kind;
        self.open_ticket.set(ticket);
        self.save_ticket.set(Some(ticket));
        self.save_docs_ticket.with(|slot| *slot = None);
        self.save_cancel.with(|slot| *slot = None);
        self.clear_save_feedback();
        self.save_context.with(|slot| {
            *slot = Some(SaveContext {
                ticket,
                display,
                captured,
                target: None,
                invalidated: false,
            })
        });
        self.save_phase.set(SavePhase::DialogPending);
        let dialog = save_file_dialog(kind);
        let answer = pick_save_path(dialog);
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = answer.await;
                note.finish_first_save_dialog(ticket, result);
            });
        });
    }

    pub(crate) fn finish_first_save_dialog(
        &self,
        ticket: u64,
        result: Result<Option<PathBuf>, String>,
    ) {
        if self.open_ticket.get_untracked() != ticket
            || self.save_ticket.get_untracked() != Some(ticket)
            || self.save_phase.get_untracked() != SavePhase::DialogPending
        {
            return;
        }
        let Some(context) = self.save_context.with(|slot| slot.clone()) else {
            return;
        };
        if context.ticket != ticket {
            return;
        }
        if context.invalidated {
            self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveStateChanged));
            return;
        }
        let state_current = !self.panel_open.get_untracked()
            && !self.open_pending.get_untracked()
            && !self.save_copy_pending_untracked()
            && self
                .session
                .with(|session| session.save_dialog_current(&context.captured));
        if !state_current {
            self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveStateChanged));
            return;
        }
        let path = match result {
            Ok(Some(path)) => path,
            Ok(None) => {
                self.finish_save_result(SaveFeedback::Status(MessageId::NoteSaveCancelled));
                return;
            }
            Err(_) => {
                self.finish_save_result(SaveFeedback::Error(MessageId::NoteCopyDialogUnavailable));
                return;
            }
        };
        let target = match SelectedFileTarget::new(path.into_os_string()) {
            Ok(target) => target,
            Err(error) => {
                self.finish_save_result(SaveFeedback::Error(save_target_error(error)));
                return;
            }
        };
        if !save_extension_matches(context.captured.kind, &target) {
            self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveFormatMismatch));
            return;
        }
        if !save_bytes_within_limit(&context.captured.bytes) {
            self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveTooLarge));
            return;
        }
        self.save_context.with(|slot| {
            if let Some(current) = slot.as_mut() {
                current.target = Some(target.clone());
            }
        });
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveBusy));
            return;
        };
        let target_id = first_save_target_id(ticket);
        let start = self.session.with(|session| {
            session.begin_first_save(context.captured.open, context.captured.revision, target_id)
        });
        match start {
            FirstSaveStart::Started {
                ticket: docs_ticket,
                bytes,
            } => {
                let request = match SelectedFileWriteRequest::new(target, bytes, ticket) {
                    Ok(request) => request,
                    Err(error) => {
                        let _ = self.session.with(|session| {
                            session.complete_first_save(docs_ticket, SaveOutcome::Failed)
                        });
                        self.sync();
                        self.finish_save_result(SaveFeedback::Error(save_request_error(error)));
                        return;
                    }
                };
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
                        let result = match worker.await {
                            Ok((worker_ticket, outcome)) => Ok((worker_ticket, outcome)),
                            Err(_) => Err(()),
                        };
                        note.finish_first_save_worker(ticket, result);
                    });
                });
            }
            FirstSaveStart::Stale => {
                self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveStateChanged));
            }
            FirstSaveStart::Refused(Refusal::IdentityExhausted) => {
                self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveTicketExhausted));
            }
            FirstSaveStart::Refused(_) => {
                self.finish_save_result(SaveFeedback::Error(MessageId::NoteSaveStartFailed));
            }
        }
    }

    pub(crate) fn finish_first_save_worker(
        &self,
        ticket: u64,
        result: Result<(u64, SelectedFileCreation), ()>,
    ) {
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        if self.open_ticket.get_untracked() != ticket
            || self.save_ticket.get_untracked() != Some(ticket)
            || self.save_phase.get_untracked() != SavePhase::WorkerRunning
        {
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
        let context = self.save_context.with(|slot| slot.clone());
        let completion = self
            .session
            .with(|session| session.complete_first_save(docs_ticket, outcome));
        if let Some(context) = context
            && let Some(target) = context.target
        {
            let target_id = first_save_target_id(ticket);
            match completion.result {
                SaveResult::Clean | SaveResult::StillDirty => {
                    if let Some(baseline) = baseline_for_bound {
                        let _ = self.session.with(|session| {
                            session.record_bound_target(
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
                        session.record_bound_target(context.captured.open, target_id, target, None)
                    });
                }
                SaveResult::Failed | SaveResult::Cancelled | SaveResult::Stale => {}
            }
        }
        self.sync();
        let feedback = save_worker_feedback(completion.result, port_outcome, panicked);
        self.finish_save_result(feedback);
    }
}

#[cfg(test)]
#[path = "flow_tests.rs"]
mod tests;
