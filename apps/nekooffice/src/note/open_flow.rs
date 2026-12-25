//! Home open-file actions, picker lifecycle state and exact open feedback.

use nekooffice_docs::{ActiveView, Page};
use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::picker::PickedFile;
use nsh_core::prelude::*;

use super::note_open::{OpenError, open_pick_request, parse_picked_file};
use super::open_disk::{OpenKind, OpenPhase};
use super::{
    BORDER, HOME_MARKDOWN_NOTICE, MUTED, NEW_FAILED, NoteError, NoteKind, NoteUi,
    OPEN_READING_TEXT, PANEL, TEXT, action_button,
};
use crate::selector::text_for;

pub(crate) const TEMPLATES_NOTICE: &str = "Templates are not connected in this slice (no vault or catalog). Markdown tabs stay open while you visit Templates; create or open one from Home.";
pub(crate) const OPEN_FILE_LABEL: &str = "Open Markdown file (memory only)…";
pub(crate) const OPEN_PENDING_TEXT: &str = "Waiting for a file selection…";
pub(crate) const OPEN_CANCELLED_TEXT: &str = "No file was selected; no tab was added.";
pub(crate) const OPEN_COPY_NOTICE: &str = "Opened as a memory copy only; the original file is not modified. Saving writes a new file and never overwrites the original.";

fn localized_action_button(
    note: NoteUi,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(on_press)
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || text_for(&note.locale_snapshot.get(), Message::new(label)))
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}

pub(crate) fn home_section(note: NoteUi) -> impl IntoElement {
    let md = note;
    let mdx = note;
    let open_disk = note;
    view()
        .flex_col()
        .gap(px(8.0))
        .disabled(move || note.home_actions_disabled())
        .child(
            text(HOME_MARKDOWN_NOTICE)
                .text_size(px(13.0))
                .text_color(TEXT)
                .test_id("note-home-notice"),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(
                    button()
                        .test_id("note-home-new-md")
                        .element_ref(&note.home_new_md_ref)
                        .on_press(move || md.new_note(NoteKind::Md))
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(BORDER)
                        .bg(PANEL)
                        .child(
                            text(move || {
                                text_for(
                                    &md.locale_snapshot.get(),
                                    Message::new(MessageId::HomeNewMd),
                                )
                            })
                            .text_size(px(13.0))
                            .text_color(TEXT),
                        ),
                )
                .child(localized_action_button(
                    note,
                    "note-home-new-mdx",
                    MessageId::HomeNewMdx,
                    move || {
                        mdx.new_note(NoteKind::Mdx);
                    },
                ))
                .child(super::tex_home::new_latex_button(note)),
        )
        .child(crate::trash::trash_button(note))
        .child(when(
            move || note.trash_open.get(),
            move || crate::trash::trash_panel(note),
        ))
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(localized_action_button(
                    note,
                    "note-home-open-disk-file",
                    MessageId::HomeOpenDiskFile,
                    move || {
                        open_disk.begin_open_disk_pick();
                    },
                ))
                .child(action_button(
                    "note-home-open-file",
                    OPEN_FILE_LABEL,
                    move || {
                        note.begin_open_pick();
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(super::tex_open_home::open_latex_button(note)),
        )
        .child(when(
            move || note.open_pending.get() && note.open_phase.get() == OpenPhase::ReadingDisk,
            move || {
                view().child(
                    text(OPEN_READING_TEXT)
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("note-open-reading"),
                )
            },
        ))
        .child(when(
            move || note.open_pending.get() && note.open_phase.get() != OpenPhase::ReadingDisk,
            move || {
                view().child(
                    text(move || super::tex_open_home::pending_text(note))
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("note-open-pending"),
                )
            },
        ))
        .child(when(
            move || note.open_status.get().is_some(),
            move || {
                view().child(
                    text(move || note.open_status.get().unwrap_or_default())
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-open-status"),
                )
            },
        ))
        .child(when(
            move || note.open_error.get().is_some(),
            move || {
                view().child(
                    text(move || note.open_error.get().unwrap_or_default())
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-open-error"),
                )
            },
        ))
        .child(when(
            move || note.new_failed.get(),
            move || {
                view().child(
                    text(NEW_FAILED)
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-new-failed"),
                )
            },
        ))
}

pub(crate) fn templates_notice() -> impl IntoElement {
    view().child(
        text(TEMPLATES_NOTICE)
            .text_size(px(13.0))
            .text_color(MUTED)
            .test_id("note-templates-notice"),
    )
}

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
                    .set(Some(OpenError::InputPending.message().to_owned()));
                return;
            }
            Err(_) => return,
        }
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.open_error
                .set(Some(OpenError::TicketExhausted.message().to_owned()));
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
                .set(Some(OpenError::StatusChanged.message().to_owned()));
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
                .set(Some(OpenError::StatusChanged.message().to_owned()));
            return;
        }
        let Some(file) = files.first() else {
            self.open_error.set(None);
            self.open_status.set(Some(OPEN_CANCELLED_TEXT.to_owned()));
            return;
        };
        let opened = match parse_picked_file(file) {
            Ok(opened) => opened,
            Err(error) => {
                self.open_status.set(None);
                self.open_error.set(Some(error.message().to_owned()));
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
                    .set(Some(OpenError::SequenceExhausted.message().to_owned()));
            }
            Err(_) => {
                self.open_status.set(None);
                self.open_error
                    .set(Some(OpenError::StatusChanged.message().to_owned()));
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
