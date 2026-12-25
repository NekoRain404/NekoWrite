//! Native picker flow for opening a `.tex` file as a memory-only copy. It
//! shares the Home open ticket/signals while keeping Note result handling
//! isolated by `OpenKind`.

use nekooffice_docs::{ActiveView, Page};
use nekooffice_localization::{Message, MessageId};
use nsh_core::picker::PickedFile;
use nsh_core::prelude::*;

use crate::selector::text_for;

use super::open_disk::{OpenKind, OpenPhase};
use super::tex_open::{open_tex_pick_request, parse_picked_tex};
use super::{IME_PENDING, NoteError, NoteUi};

impl NoteUi {
    fn tex_dialog_current(&self, ticket: u64) -> bool {
        self.open_ticket.get_untracked() == ticket
            && self.open_pending.get_untracked()
            && self.open_kind.get_untracked() == Some(OpenKind::TexFile)
            && self.open_phase.get_untracked() == OpenPhase::DialogPending
    }

    fn tex_state_changed(&self, input_pending: bool) -> bool {
        self.prompt_live_untracked()
            || self.panel_open.get_untracked()
            || self.view.get_untracked().active != ActiveView::Page(Page::Home)
            || self.trash_reservation_active()
            || input_pending
    }

    fn tex_open_message(&self, id: MessageId) -> String {
        text_for(&self.locale_snapshot.get_untracked(), Message::new(id))
    }

    fn finish_tex_error(&self, id: MessageId) {
        self.open_status.set(None);
        self.open_error.set(Some(self.tex_open_message(id)));
    }

    pub(crate) fn begin_open_tex_pick(&self) {
        if self.trash_reservation_active() || self.trash_panel_busy_untracked() {
            self.set_trash_busy_status();
            return;
        }
        if self.prompt_live_untracked()
            || self.history_restore_pending.get_untracked()
            || self.open_pending.get_untracked()
            || self.save_copy_pending_untracked()
            || self.save_pending_untracked()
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
                self.open_error.set(Some(IME_PENDING.to_owned()));
                return;
            }
            Err(_) => return,
        }
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.finish_tex_error(MessageId::TexOpenExhausted);
            return;
        };
        self.open_ticket.set(ticket);
        self.open_kind.set(Some(OpenKind::TexFile));
        self.open_phase.set(OpenPhase::DialogPending);
        self.open_pending.set(true);
        let answer = nsh_core::element::pick_files(open_tex_pick_request());
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let files = answer.await;
                note.finish_open_tex_pick(ticket, files);
            });
        });
    }

    pub(crate) fn finish_open_tex_pick(&self, ticket: u64, files: Vec<PickedFile>) {
        if !self.tex_dialog_current(ticket) {
            return;
        }
        self.open_pending.set(false);
        self.open_phase.set(OpenPhase::Idle);
        self.open_kind.set(None);
        let input_pending = self
            .session
            .with(|session| session.can_begin_open().is_err());
        if self.tex_state_changed(input_pending) {
            self.finish_tex_error(MessageId::TexOpenStateChanged);
            return;
        }
        let Some(file) = files.first() else {
            self.open_error.set(None);
            self.open_status
                .set(Some(self.tex_open_message(MessageId::TexOpenCancelled)));
            return;
        };
        let opened = match parse_picked_tex(file) {
            Ok(opened) => opened,
            Err(error) => {
                self.finish_tex_error(error.message_id());
                return;
            }
        };
        match self.session.with(|session| session.open_tex_memory(opened)) {
            Ok(_) => {
                self.open_status.set(None);
                self.open_error.set(None);
                self.new_failed.set(false);
                self.clear_feedback();
                self.status.set(None);
                self.sync();
            }
            Err(NoteError::SequenceExhausted) => {
                self.finish_tex_error(MessageId::TexOpenExhausted);
            }
            Err(_) => self.finish_tex_error(MessageId::TexOpenStateChanged),
        }
    }
}

#[cfg(test)]
#[path = "tex_open_flow_guard.rs"]
mod tests;
