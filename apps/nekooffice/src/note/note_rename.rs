//! Inline display-title rename UI and its lightweight generation-guarded state.
//!
//! Rename is synchronous and memory-only: it never edits the body, dirty
//! state, revision, opened-copy origin or any file, and stale callbacks from
//! a cancelled/re-entered form are dropped by the open+generation guard.

use nekooffice_docs::OpenId;
use nsh_core::element::input;
use nsh_core::prelude::*;

use super::note_tabs_tex::resolve_title;
use super::{BORDER, IME_PENDING, NoteTitleError, NoteUi, TEXT, TabTitleKind, action_button};

pub(crate) const RENAME_LABEL: &str = "Rename…";
pub(crate) const RENAME_INPUT_LABEL: &str = "Document title";
pub(crate) const RENAME_CONFIRM_LABEL: &str = "Save title";
pub(crate) const RENAME_CANCEL_LABEL: &str = "Cancel";
pub(crate) const RENAME_EMPTY: &str = "Enter a title; the title was not changed.";
pub(crate) const RENAME_TOO_LONG: &str = "The title is too long; the title was not changed.";
pub(crate) const RENAME_NO_TAB: &str = "The tab is no longer open; the title was not changed.";

pub(crate) fn rename_title_slot(note: NoteUi, open: OpenId) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(4.0))
        .child(when(
            move || note.rename_is_open(open),
            move || rename_form(note, open),
        ))
        .child(when(
            move || !note.rename_is_open(open),
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        text(move || {
                            note.view
                                .get()
                                .active_doc
                                .filter(|doc| doc.open == open)
                                .map(|doc| {
                                    resolve_title(
                                        &note.locale_snapshot.get(),
                                        doc.title_kind,
                                        &doc.title,
                                    )
                                })
                                .unwrap_or_default()
                        })
                        .text_size(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(TEXT)
                        .test_id("note-doc-title"),
                    )
                    .child(when(
                        move || note.rename_button_visible(open),
                        move || {
                            action_button("note-rename", RENAME_LABEL, move || {
                                note.begin_rename();
                            })
                        },
                    ))
            },
        ))
}

fn rename_form(note: NoteUi, open: OpenId) -> impl IntoElement {
    let generation = note.rename_generation.get_untracked();
    let change_note = note;
    let composition_note = note;
    let confirm_note = note;
    let cancel_note = note;
    view()
        .flex_col()
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    input()
                        .test_id("note-rename-input")
                        .label(RENAME_INPUT_LABEL)
                        .value(move || note.rename_text.get())
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(BORDER)
                        .on_change(move |text: &str| {
                            change_note.rename_input_changed(open, generation, text);
                        })
                        .on_composition_change(move |event: &Composition| {
                            composition_note.rename_composition_changed(
                                open,
                                generation,
                                event.composing,
                            );
                        }),
                )
                .child(action_button(
                    "note-rename-confirm",
                    RENAME_CONFIRM_LABEL,
                    move || {
                        confirm_note.confirm_rename(open, generation);
                    },
                ))
                .child(action_button(
                    "note-rename-cancel",
                    RENAME_CANCEL_LABEL,
                    move || {
                        cancel_note.cancel_rename(open, generation);
                    },
                )),
        )
        .child(when(
            move || note.rename_error.get().is_some(),
            move || {
                view().child(
                    text(move || note.rename_error.get().unwrap_or_default())
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-rename-error"),
                )
            },
        ))
}

impl NoteUi {
    pub(crate) fn rename_is_open(&self, open: OpenId) -> bool {
        self.rename_open.get() == Some(open)
    }

    pub(crate) fn rename_button_visible(&self, open: OpenId) -> bool {
        let _ = self.trash_reservations.get();
        let view = self.view.get();
        if self.rename_open.get().is_some() {
            return false;
        }
        let Some(doc) = view.active_doc.as_ref() else {
            return false;
        };
        view.prompt.is_none()
            && doc.open == open
            && !doc.input_pending
            && !self.open_pending.get()
            && !self.save_copy_pending()
            && !self.save_pending()
            && !self.trash_reservation_active()
    }

    pub(crate) fn begin_rename(&self) {
        if self.trash_reservation_active() {
            self.set_trash_busy_status();
            return;
        }

        let view = self.view.get_untracked();
        if view.prompt.is_some()
            || self.open_pending.get_untracked()
            || self.save_copy_pending_untracked()
            || self.save_pending_untracked()
        {
            return;
        }
        let Some(doc) = view.active_doc else {
            return;
        };
        if doc.input_pending {
            return;
        }
        let raw_title = if doc.title_kind == TabTitleKind::Literal {
            self.session.with(|session| session.active_raw_title())
        } else {
            Some(resolve_title(
                &self.locale_snapshot.get_untracked(),
                doc.title_kind,
                &doc.title,
            ))
        };
        let Some(raw_title) = raw_title else {
            return;
        };
        let Some(next_generation) = self.rename_generation.get_untracked().checked_add(1) else {
            return;
        };
        self.rename_generation.set(next_generation);
        self.rename_text.set(raw_title);
        self.rename_composing.set(false);
        self.rename_error.set(None);
        self.rename_open.set(Some(doc.open));
    }

    pub(crate) fn invalidate_rename(&self) {
        self.rename_open.set(None);
        self.rename_text.set(String::new());
        self.rename_composing.set(false);
        self.rename_error.set(None);
        if let Some(next) = self.rename_generation.get_untracked().checked_add(1) {
            self.rename_generation.set(next);
        }
    }

    fn rename_callback_current(&self, open: OpenId, generation: u64) -> bool {
        rename_callback_matches(
            self.rename_open.get_untracked(),
            self.rename_generation.get_untracked(),
            open,
            generation,
        )
    }

    pub(crate) fn rename_input_changed(&self, open: OpenId, generation: u64, text: &str) {
        if !self.rename_callback_current(open, generation) {
            return;
        }
        self.rename_text.set(text.to_owned());
        self.rename_error.set(None);
    }

    pub(crate) fn rename_composition_changed(
        &self,
        open: OpenId,
        generation: u64,
        composing: bool,
    ) {
        if !self.rename_callback_current(open, generation) {
            return;
        }
        self.rename_composing.set(composing);
    }

    pub(crate) fn cancel_rename(&self, open: OpenId, generation: u64) {
        if !self.rename_callback_current(open, generation) {
            return;
        }
        self.invalidate_rename();
    }

    pub(crate) fn confirm_rename(&self, open: OpenId, generation: u64) {
        if !self.rename_callback_current(open, generation) {
            return;
        }
        if self.trash_reservation_active() {
            self.set_trash_busy_status();
            return;
        }
        if self.rename_composing.get_untracked()
            || self
                .session
                .with(|session| session.tab_input_pending(open))
                .unwrap_or(false)
        {
            self.rename_error.set(Some(IME_PENDING.to_owned()));
            return;
        }
        let raw_title = self.rename_text.get_untracked();
        match self.session.with(|session| session.rename(open, raw_title)) {
            Ok(()) => {
                self.invalidate_rename();
                self.sync_rename_view();
            }
            Err(NoteTitleError::PromptActive) => {}
            Err(error) => self
                .rename_error
                .set(Some(rename_error_text(error).to_owned())),
        }
    }

    fn sync_rename_view(&self) {
        let view = self.session.with(|session| session.view());
        self.view.set(view);
    }
}

fn rename_callback_matches(
    current_open: Option<OpenId>,
    current_generation: u64,
    open: OpenId,
    generation: u64,
) -> bool {
    current_open == Some(open) && current_generation == generation
}

fn rename_error_text(error: NoteTitleError) -> &'static str {
    match error {
        NoteTitleError::Empty => RENAME_EMPTY,
        NoteTitleError::TooLong => RENAME_TOO_LONG,
        NoteTitleError::NoSuchTab => RENAME_NO_TAB,
        NoteTitleError::InputPending | NoteTitleError::PromptActive => IME_PENDING,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        RENAME_EMPTY, RENAME_NO_TAB, RENAME_TOO_LONG, rename_callback_matches, rename_error_text,
    };
    use crate::note::{IME_PENDING, NoteKind, NoteSeed, NoteSession, NoteTitleError};

    #[test]
    fn rename_error_copy_is_exact() {
        for (error, expected) in [
            (NoteTitleError::Empty, RENAME_EMPTY),
            (NoteTitleError::TooLong, RENAME_TOO_LONG),
            (NoteTitleError::NoSuchTab, RENAME_NO_TAB),
            (NoteTitleError::InputPending, IME_PENDING),
            (NoteTitleError::PromptActive, IME_PENDING),
        ] {
            assert_eq!(rename_error_text(error), expected);
        }
    }

    #[test]
    fn stale_rename_callbacks_are_rejected_by_open_and_generation() {
        let mut session = NoteSession::new(NoteSeed::default());
        let first = session.new_note(NoteKind::Md).expect("md");
        let second = session.new_note(NoteKind::Mdx).expect("mdx");
        assert!(rename_callback_matches(Some(first), 2, first, 2));
        assert!(!rename_callback_matches(Some(first), 3, first, 2));
        assert!(!rename_callback_matches(Some(second), 2, first, 2));
        assert!(!rename_callback_matches(None, 2, first, 2));
    }
}
