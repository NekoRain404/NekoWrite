//! UI orchestration for create-only Writer Save a copy.
//!
//! Copy snapshots the exact original bytes and never creates a docs SaveTicket
//! or rebinds the Writer preview tab. Its pending phase joins the shared
//! save-like gate while its feedback stays in the independent WriterCopyUi.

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
use super::writer_copy::{
    WriterCopyFeedback, WriterCopyPhase, writer_copy_bytes_within_limit,
    writer_copy_capture_feedback, writer_copy_dialog, writer_copy_request_error,
    writer_copy_target_error, writer_copy_worker_feedback,
};

impl NoteUi {
    fn writer_copy_dialog_current(&self, ticket: u64) -> bool {
        self.open_ticket.get_untracked() == ticket
            && self.writer_copy.with(|ui| {
                ui.phase.get_untracked() == WriterCopyPhase::DialogPending
                    && ui.ticket.get_untracked() == Some(ticket)
                    && ui.context.with(|slot| {
                        slot.as_ref()
                            .is_some_and(|context| context.ticket == ticket)
                    })
            })
    }

    pub(crate) fn begin_writer_copy(&self) {
        // The button is already disabled for shared guards. If a click still
        // arrives after a guard changed, stay silent like TeX copy: no feedback,
        // ticket, dialog or worker is created for this blocked attempt.
        if !self.writer_copy_available_untracked() {
            return;
        }
        self.invalidate_rename();
        self.clear_save_result();
        let captured = match self
            .session
            .with(|session| session.capture_active_writer_copy())
        {
            Ok(captured) => captured,
            Err(error) => {
                if let Some(feedback) = writer_copy_capture_feedback(error) {
                    self.finish_writer_copy_result(feedback);
                }
                return;
            }
        };
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.finish_writer_copy_result(WriterCopyFeedback::Error(
                MessageId::WriterCopyNotStarted,
            ));
            return;
        };
        self.open_ticket.set(ticket);
        let ui = self.writer_copy.with(|ui| *ui);
        ui.start_dialog(ticket, captured.clone());
        let answer = pick_save_path(writer_copy_dialog(captured.format, &captured.leaf));
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = answer.await;
                note.finish_writer_copy_dialog(ticket, result);
            });
        });
    }

    pub(crate) fn finish_writer_copy_dialog(
        &self,
        ticket: u64,
        result: Result<Option<std::path::PathBuf>, String>,
    ) {
        if !self.writer_copy_dialog_current(ticket) {
            return;
        }
        let Some(context) = self
            .writer_copy
            .with(|ui| ui.context.with(|slot| slot.clone()))
        else {
            return;
        };
        if context.ticket != ticket {
            return;
        }
        if context.invalidated {
            self.finish_writer_copy_result(WriterCopyFeedback::Error(
                MessageId::WriterCopyNotStarted,
            ));
            return;
        }
        let state_current = !self.panel_open.get_untracked()
            && !self.open_pending.get_untracked()
            && !self.save_copy_pending_untracked()
            && !self.trash_reservation_active()
            && self
                .session
                .with(|session| session.writer_copy_dialog_current(context.captured.open));
        if !state_current {
            self.finish_writer_copy_result(WriterCopyFeedback::Error(
                MessageId::WriterCopyNotStarted,
            ));
            return;
        }
        let path = match result {
            Ok(Some(path)) => path,
            Ok(None) => {
                self.finish_writer_copy_result(WriterCopyFeedback::Status(
                    MessageId::WriterCopyCancelled,
                ));
                return;
            }
            Err(_) => {
                self.finish_writer_copy_result(WriterCopyFeedback::Error(
                    MessageId::WriterCopyNotStarted,
                ));
                return;
            }
        };
        let target = match context.captured.format {
            nekooffice_writer::DocFileFormat::Docx => {
                SelectedFileTarget::new_docx(path.into_os_string())
            }
            nekooffice_writer::DocFileFormat::Odt => {
                SelectedFileTarget::new_odt(path.into_os_string())
            }
        };
        let target = match target {
            Ok(target) => target,
            Err(error) => {
                self.finish_writer_copy_result(WriterCopyFeedback::Error(
                    writer_copy_target_error(error),
                ));
                return;
            }
        };
        if !context.captured.format.matches_leaf(target.leaf_str()) {
            self.finish_writer_copy_result(WriterCopyFeedback::Error(
                MessageId::WriterCopyWrongType,
            ));
            return;
        }
        if !writer_copy_bytes_within_limit(&context.captured.bytes) {
            self.finish_writer_copy_result(WriterCopyFeedback::Error(
                MessageId::WriterCopyNotStarted,
            ));
            return;
        }
        // Shared guards passed when the dialog opened, but another Note/TeX/Writer
        // worker may take the lease while the picker is open. This dialog-time
        // lease contention is the one guard race that reports `WriterCopyBlocked`.
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.finish_writer_copy_result(WriterCopyFeedback::Error(MessageId::WriterCopyBlocked));
            return;
        };
        let request_bytes = context.captured.bytes.as_ref().to_vec();
        let request = match SelectedFileWriteRequest::new(target, request_bytes, ticket) {
            Ok(request) => request,
            Err(error) => {
                self.finish_writer_copy_result(writer_copy_request_error(error));
                return;
            }
        };
        let ui = self.writer_copy.with(|ui| *ui);
        ui.context.with(|slot| {
            if let Some(context) = slot.as_mut() {
                context.target = Some(request.target().clone());
            }
        });
        ui.status.set(None);
        ui.error.set(None);
        ui.phase.set(WriterCopyPhase::WorkerRunning);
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
                note.finish_writer_copy_worker(ticket, result);
            });
        });
    }

    pub(crate) fn finish_writer_copy_worker(
        &self,
        ticket: u64,
        result: Result<(u64, SelectedFileCreation), ()>,
    ) {
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        let current = self.open_ticket.get_untracked() == ticket
            && self.writer_copy.with(|ui| {
                ui.phase.get_untracked() == WriterCopyPhase::WorkerRunning
                    && ui.ticket.get_untracked() == Some(ticket)
                    && ui.context.with(|slot| {
                        slot.as_ref()
                            .is_some_and(|context| context.ticket == ticket)
                    })
            });
        if !current {
            return;
        }
        let tab_current = self
            .writer_copy
            .with(|ui| ui.context.with(|slot| slot.clone()))
            .is_some_and(|context| {
                self.session
                    .with(|session| session.writer_copy_dialog_current(context.captured.open))
            });
        let feedback = if tab_current {
            writer_copy_worker_feedback(ticket, result)
        } else {
            WriterCopyFeedback::Error(MessageId::WriterCopyStale)
        };
        self.finish_writer_copy_result(feedback);
    }
}
