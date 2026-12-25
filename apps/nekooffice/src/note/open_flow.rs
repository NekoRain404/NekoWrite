//! Home open-file actions, picker lifecycle state and exact open feedback.

use nekooffice_docs::{ActiveView, Page};
use nekooffice_localization::MessageId;
use nsh_core::picker::PickedFile;
use nsh_core::prelude::*;

use super::note_open::{OpenError, open_pick_request, parse_picked_file};
use super::open_disk::{OpenKind, OpenPhase};
use super::{NoteError, NoteUi};

impl NoteUi {
    pub(crate) fn home_actions_disabled(&self) -> bool {
        self.prompt_live()
            || self.open_pending.get()
            || self.save_copy_pending()
            || self.save_pending()
            || self.trash_reservation_active()
            || self.trash_panel_busy()
    }

    pub(crate) fn invalidate_open(&self) {
        if let Some(cancel) = self.disk_open_cancel.with(|slot| slot.take()) {
            cancel.cancel();
        }
        self.open_pending.set(false);
        self.open_phase.set(OpenPhase::Idle);
        self.open_kind.set(None);
        self.open_status.set(None);
        self.open_error.set(None);
        self.clear_tex_project_state();
        self.invalidate_rename();
    }

    pub(crate) fn clear_open_feedback(&self) {
        self.open_status.set(None);
        self.open_error.set(None);
    }

    pub(crate) fn begin_open_pick(&self) {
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
                self.open_error
                    .set(Some(OpenError::InputPending.message_id()));
                return;
            }
            Err(_) => return,
        }
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.open_error
                .set(Some(OpenError::TicketExhausted.message_id()));
            return;
        };
        self.open_ticket.set(ticket);
        self.open_kind.set(Some(OpenKind::MemoryCopy));
        self.open_phase.set(OpenPhase::DialogPending);
        self.open_pending.set(true);
        let answer = nsh_core::element::pick_files(open_pick_request());
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let files = answer.await;
                note.finish_open_pick(ticket, files);
            });
        });
    }

    pub(crate) fn finish_open_pick(&self, ticket: u64, files: Vec<PickedFile>) {
        if self.open_ticket.get_untracked() != ticket
            || !self.open_pending.get_untracked()
            || self.open_kind.get_untracked() != Some(OpenKind::MemoryCopy)
            || self.open_phase.get_untracked() != OpenPhase::DialogPending
        {
            return;
        }
        self.open_pending.set(false);
        self.open_phase.set(OpenPhase::Idle);
        self.open_kind.set(None);
        if self.trash_reservation_active() {
            self.open_status.set(None);
            self.open_error
                .set(Some(OpenError::StatusChanged.message_id()));
            return;
        }
        let input_pending = self
            .session
            .with(|session| session.can_begin_open().is_err());
        if result_state_changed(
            self.prompt_live_untracked(),
            self.panel_open.get_untracked(),
            self.view.get_untracked().active == ActiveView::Page(Page::Home),
            input_pending,
        ) {
            self.open_status.set(None);
            self.open_error
                .set(Some(OpenError::StatusChanged.message_id()));
            return;
        }
        let Some(file) = files.first() else {
            self.open_error.set(None);
            self.open_status.set(Some(MessageId::NoteOpenCancelled));
            return;
        };
        let opened = match parse_picked_file(file) {
            Ok(opened) => opened,
            Err(error) => {
                self.open_status.set(None);
                self.open_error.set(Some(error.message_id()));
                return;
            }
        };
        let result = self.session.with(|session| {
            session.open_source_with_raw(
                opened.kind,
                opened.title,
                opened.raw_title,
                &opened.source,
            )
        });
        match result {
            Ok(_) => {
                self.open_status.set(None);
                self.open_error.set(None);
                self.new_failed.set(false);
                self.clear_feedback();
                self.status.set(None);
                self.sync();
            }
            Err(NoteError::SequenceExhausted) => {
                self.open_status.set(None);
                self.open_error
                    .set(Some(OpenError::SequenceExhausted.message_id()));
            }
            Err(_) => {
                self.open_status.set(None);
                self.open_error
                    .set(Some(OpenError::StatusChanged.message_id()));
            }
        }
    }
}

fn result_state_changed(
    prompt_live: bool,
    panel_open: bool,
    on_home: bool,
    input_pending: bool,
) -> bool {
    prompt_live || panel_open || !on_home || input_pending
}

#[cfg(test)]
mod tests {
    use super::result_state_changed;

    #[test]
    fn late_result_state_changes_are_guarded_on_every_modal_condition() {
        assert!(!result_state_changed(false, false, true, false));
        assert!(result_state_changed(true, false, true, false));
        assert!(result_state_changed(false, true, true, false));
        assert!(result_state_changed(false, false, false, false));
        assert!(result_state_changed(false, false, true, true));
    }
}
