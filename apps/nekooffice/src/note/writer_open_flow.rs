//! Native picker and blocking preview flow for a Writer file.

use std::sync::Arc;

use nekooffice_docs::{ActiveView, Page};
use nekooffice_writer::{MAX_WRITER_PREVIEW_CHARS, WriterCodecPort, WriterPreview};
use nsh_core::element::blocking;
use nsh_core::picker::PickedFile;
use nsh_core::prelude::*;

use super::open_disk::{OpenKind, OpenPhase};
use super::writer_open::{
    OpenedWriter, PickedWriter, WriterOpenError, open_writer_pick_request, parse_picked_writer,
};
use super::{NoteError, NoteUi};

impl NoteUi {
    fn writer_dialog_current(&self, ticket: u64) -> bool {
        self.open_ticket.get_untracked() == ticket
            && self.open_pending.get_untracked()
            && self.open_kind.get_untracked() == Some(OpenKind::WriterFile)
            && self.open_phase.get_untracked() == OpenPhase::DialogPending
    }

    fn writer_read_current(&self, ticket: u64) -> bool {
        self.open_ticket.get_untracked() == ticket
            && self.open_pending.get_untracked()
            && self.open_kind.get_untracked() == Some(OpenKind::WriterFile)
            && self.open_phase.get_untracked() == OpenPhase::ReadingWriter
    }

    fn writer_state_changed(&self) -> bool {
        let input_pending = self
            .session
            .with(|session| session.can_begin_open().is_err());
        self.prompt_live_untracked()
            || self.panel_open.get_untracked()
            || self.view.get_untracked().active != ActiveView::Page(Page::Home)
            || self.trash_reservation_active()
            || self.save_copy_pending_untracked()
            || self.save_pending_untracked()
            || self.history_restore_pending.get_untracked()
            || input_pending
    }

    fn reset_writer_open_state(&self) {
        self.open_pending.set(false);
        self.open_phase.set(OpenPhase::Idle);
        self.open_kind.set(None);
    }

    fn finish_writer_error(&self, error: WriterOpenError) {
        self.reset_writer_open_state();
        self.open_status.set(None);
        self.open_error.set(Some(error.message_id()));
    }

    fn finish_writer_success(&self) {
        self.reset_writer_open_state();
        self.open_status.set(None);
        self.open_error.set(None);
        self.new_failed.set(false);
        self.clear_feedback();
        self.status.set(None);
        self.sync();
    }

    pub(crate) fn begin_open_writer_pick(&self) {
        if self.trash_reservation_active() || self.trash_panel_busy_untracked() {
            self.set_trash_busy_status();
            return;
        }
        if self.prompt_live_untracked()
            || self.history_restore_pending.get_untracked()
            || self.open_pending.get_untracked()
            || self.save_copy_pending_untracked()
            || self.save_pending_untracked()
            || self.panel_open.get_untracked()
        {
            return;
        }
        self.invalidate_rename();
        self.clear_save_result();
        self.clear_open_feedback();
        self.open_phase.set(OpenPhase::Idle);
        self.open_kind.set(None);
        match self.session.with(|session| session.can_begin_open()) {
            Ok(()) => {}
            Err(NoteError::PromptActive) => return,
            Err(NoteError::InputPending(_)) => {
                self.open_error
                    .set(Some(WriterOpenError::StateChanged.message_id()));
                return;
            }
            Err(_) => return,
        }
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.finish_writer_error(WriterOpenError::TicketExhausted);
            return;
        };
        self.open_ticket.set(ticket);
        self.open_kind.set(Some(OpenKind::WriterFile));
        self.open_phase.set(OpenPhase::DialogPending);
        self.open_pending.set(true);
        let answer = nsh_core::element::pick_files(open_writer_pick_request());
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let files = answer.await;
                note.finish_open_writer_pick(ticket, files);
            });
        });
    }

    pub(crate) fn finish_open_writer_pick(&self, ticket: u64, files: Vec<PickedFile>) {
        if !self.writer_dialog_current(ticket) {
            return;
        }
        if self.writer_state_changed() {
            self.finish_writer_error(WriterOpenError::StateChanged);
            return;
        }
        let Some(file) = files.first() else {
            self.reset_writer_open_state();
            self.open_error.set(None);
            self.open_status
                .set(Some(WriterOpenError::Cancelled.message_id()));
            return;
        };
        let picked = match parse_picked_writer(file) {
            Ok(picked) => picked,
            Err(error) => {
                self.finish_writer_error(error);
                return;
            }
        };
        self.open_phase.set(OpenPhase::ReadingWriter);
        let PickedWriter {
            title,
            leaf,
            format,
            original,
        } = picked;
        let codec: Arc<dyn WriterCodecPort> = self.writer_codec.get();
        let worker_bytes = Arc::clone(&original);
        let worker =
            blocking(move || codec.preview(format, &worker_bytes, MAX_WRITER_PREVIEW_CHARS));
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = worker.await.map_err(|_| ());
                note.finish_open_writer_worker(ticket, title, leaf, format, original, result);
            });
        });
    }

    pub(crate) fn finish_open_writer_worker(
        &self,
        ticket: u64,
        title: String,
        leaf: String,
        format: nekooffice_writer::DocFileFormat,
        original: Arc<[u8]>,
        result: Result<Result<WriterPreview, nekooffice_writer::WriterCodecError>, ()>,
    ) {
        if !self.writer_read_current(ticket) {
            return;
        }
        if self.writer_state_changed() {
            self.finish_writer_error(WriterOpenError::StateChanged);
            return;
        }
        let preview = match result {
            Ok(Ok(preview)) => preview,
            Ok(Err(error)) => {
                self.finish_writer_error(WriterOpenError::from(error));
                return;
            }
            Err(()) => {
                self.finish_writer_error(WriterOpenError::WorkerFailed);
                return;
            }
        };
        let opened = OpenedWriter {
            title,
            leaf,
            format,
            preview,
            original,
        };
        match self
            .session
            .with(|session| session.open_writer_preview(opened))
        {
            Ok(_) => self.finish_writer_success(),
            Err(error) => {
                let mapped = error.to_open_error();
                debug_assert_eq!(error.message_id(), mapped.message_id());
                self.finish_writer_error(mapped);
            }
        }
    }
}
