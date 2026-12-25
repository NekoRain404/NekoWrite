//! UI orchestration for create-only TeX Save a copy.
//!
//! Copy snapshots `TexSource::bytes()` and never creates a docs SaveTicket or
//! rebinds the source tab. Its pending phase joins the shared save-like gate
//! so tab switches, navigation and close requests wait instead of silently
//! dropping a possible publish.

use std::sync::Arc;

use nekooffice_localization::MessageId;
use nekooffice_platform::{
    CancelFlag, SelectedFileCreation, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteRequest,
};
use nsh_core::element::{blocking, pick_save_path};
use nsh_core::prelude::*;

use super::NoteUi;
use super::note_file_lease::FileWorkerLease;
use super::tex_copy::{
    TexCopyFeedback, TexCopyPhase, tex_copy_bytes_within_limit, tex_copy_capture_feedback,
    tex_copy_dialog, tex_copy_request_error, tex_copy_target_error, tex_copy_worker_feedback,
};

impl NoteUi {
    pub(crate) fn begin_tex_copy(&self) {
        if !self.tex_copy_available_untracked() {
            return;
        }
        self.invalidate_rename();
        self.clear_save_result();
        let captured = match self
            .session
            .with(|session| session.capture_active_tex_copy())
        {
            Ok(captured) => captured,
            Err(error) => {
                if let Some(feedback) = tex_copy_capture_feedback(error) {
                    self.finish_tex_copy_result(feedback);
                }
                return;
            }
        };
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.finish_tex_copy_result(TexCopyFeedback::Error(MessageId::TexCopyNotStarted));
            return;
        };
        self.open_ticket.set(ticket);
        let ui = self.tex_copy.with(|ui| *ui);
        ui.start_dialog(ticket, captured);
        let answer = pick_save_path(tex_copy_dialog());
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = answer.await;
                note.finish_tex_copy_dialog(ticket, result);
            });
        });
    }

    fn tex_copy_dialog_current(&self, ticket: u64) -> bool {
        self.open_ticket.get_untracked() == ticket
            && self.tex_copy.with(|ui| {
                ui.phase.get_untracked() == TexCopyPhase::DialogPending
                    && ui.ticket.get_untracked() == Some(ticket)
                    && ui.context.with(|slot| {
                        slot.as_ref()
                            .is_some_and(|context| context.ticket == ticket)
                    })
            })
    }

    pub(crate) fn finish_tex_copy_dialog(
        &self,
        ticket: u64,
        result: Result<Option<std::path::PathBuf>, String>,
    ) {
        if !self.tex_copy_dialog_current(ticket) {
            return;
        }
        let Some(context) = self
            .tex_copy
            .with(|ui| ui.context.with(|slot| slot.clone()))
        else {
            return;
        };
        if context.ticket != ticket {
            return;
        }
        if context.invalidated {
            self.finish_tex_copy_result(TexCopyFeedback::Error(MessageId::TexCopyNotStarted));
            return;
        }
        let state_current = !self.panel_open.get_untracked()
            && !self.open_pending.get_untracked()
            && !self.save_copy_pending_untracked()
            && !self.trash_reservation_active()
            && self
                .session
                .with(|session| session.tex_copy_dialog_current(context.captured.open));
        if !state_current {
            self.finish_tex_copy_result(TexCopyFeedback::Error(MessageId::TexCopyNotStarted));
            return;
        }
        let path = match result {
            Ok(Some(path)) => path,
            Ok(None) => {
                self.finish_tex_copy_result(TexCopyFeedback::Status(MessageId::TexCopyCancelled));
                return;
            }
            Err(_) => {
                self.finish_tex_copy_result(TexCopyFeedback::Error(MessageId::TexCopyNotStarted));
                return;
            }
        };
        let target = match SelectedFileTarget::new_tex(path.into_os_string()) {
            Ok(target) => target,
            Err(error) => {
                self.finish_tex_copy_result(TexCopyFeedback::Error(tex_copy_target_error(error)));
                return;
            }
        };
        if !tex_copy_bytes_within_limit(&context.captured.bytes) {
            self.finish_tex_copy_result(TexCopyFeedback::Error(MessageId::TexCopyNotStarted));
            return;
        }
        let request =
            match SelectedFileWriteRequest::new(target, context.captured.bytes.clone(), ticket) {
                Ok(request) => request,
                Err(error) => {
                    self.finish_tex_copy_result(tex_copy_request_error(error));
                    return;
                }
            };
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.finish_tex_copy_result(TexCopyFeedback::Error(MessageId::TexCopyNotStarted));
            return;
        };
        let ui = self.tex_copy.with(|ui| *ui);
        ui.status.set(None);
        ui.error.set(None);
        ui.phase.set(TexCopyPhase::WorkerRunning);
        let port: Arc<dyn SelectedFilePort> = self.selected_file.get();
        let worker = blocking(move || {
            let _lease = lease;
            // There is no worker-cancel control; this flag is never cancelled.
            // A Cancelled outcome is reachable only from a scripted or
            // port-internal result, never from a UI action in this slice.
            let creation = port.write_new_file_with_baseline(&request, &CancelFlag::new());
            (ticket, creation)
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = worker.await.map_err(|_| ());
                note.finish_tex_copy_worker(ticket, result);
            });
        });
    }

    pub(crate) fn finish_tex_copy_worker(
        &self,
        ticket: u64,
        result: Result<(u64, SelectedFileCreation), ()>,
    ) {
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        let current = self.open_ticket.get_untracked() == ticket
            && self.tex_copy.with(|ui| {
                ui.phase.get_untracked() == TexCopyPhase::WorkerRunning
                    && ui.ticket.get_untracked() == Some(ticket)
                    && ui.context.with(|slot| {
                        slot.as_ref()
                            .is_some_and(|context| context.ticket == ticket)
                    })
            });
        if !current {
            return;
        }
        let feedback = tex_copy_worker_feedback(ticket, result);
        self.finish_tex_copy_result(feedback);
    }
}

#[cfg(test)]
#[path = "tex_copy_flow_guard.rs"]
mod tests;
