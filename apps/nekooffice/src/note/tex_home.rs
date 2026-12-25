//! Home entry and creation for the memory-only LaTeX source tab.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use crate::selector::text_for;

use super::{BORDER, IME_PENDING, NoteError, NoteUi, PANEL, TEXT};

pub(crate) fn new_latex_button(note: NoteUi) -> impl IntoElement {
    let create = note;
    button()
        .test_id("note-home-new-latex")
        .on_press(move || create.new_tex())
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || {
                text_for(
                    &note.locale_snapshot.get(),
                    Message::new(MessageId::HomeNewLatex),
                )
            })
            .text_size(px(13.0))
            .text_color(TEXT),
        )
}

impl NoteUi {
    pub(crate) fn new_tex(&self) {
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
        self.clear_save_result();
        self.invalidate_open();
        self.invalidate_save_copy();
        match self.session.with(|session| session.new_tex()) {
            Ok(_) => {
                self.new_failed.set(false);
                self.clear_feedback();
                self.status.set(None);
                self.sync();
            }
            Err(NoteError::PromptActive) => {}
            Err(NoteError::InputPending(_)) => {
                self.status.set(Some(IME_PENDING.to_owned()));
            }
            Err(_) => {
                self.new_failed.set(true);
            }
        }
    }
}
