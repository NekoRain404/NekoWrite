//! Shared tab chip and close request path for Note and TeX tabs.

use nekooffice_docs::ActiveView;
use nsh_base::button;
use nsh_core::prelude::*;

use super::note_close_prompt;
use super::{BORDER, IME_PENDING, MUTED, NoteError, NoteUi, PANEL, TEXT, TabView};
use crate::startup_migration::SELECTED;

pub(super) fn tab_chip(tab: ReadSignal<TabView>, note: NoteUi) -> impl IntoElement {
    let open = tab.get_untracked().open;
    let display = tab.get_untracked().display;
    let tab_ref = note.tab_element_ref(open);
    let tab_id = format!("note-tab-{display}");
    let close_id = format!("note-tab-close-{display}");
    let close_tab = tab;
    let close_snapshot = note.locale_snapshot;
    view()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .child(
            button()
                .test_id(&tab_id)
                .element_ref(&tab_ref)
                .disabled(move || {
                    note.prompt_live() || note.save_pending() || note.trash_reservation_active()
                })
                .on_press(move || note.activate_tab(open))
                .px(px(7.0))
                .py(px(4.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(BORDER)
                .bg(move || {
                    if note.view.get().active == ActiveView::Document(open) {
                        SELECTED
                    } else {
                        PANEL
                    }
                })
                .child(
                    text(move || {
                        super::note_tabs_tex::label(&note.locale_snapshot.get(), &tab.get())
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT),
                ),
        )
        .child(
            button()
                .test_id(&close_id)
                .disabled(move || note.prompt_live() || note.trash_reservation_active())
                .accessibility_label(move || {
                    Some(SharedString::from(super::note_tabs_tex::close_label(
                        &close_snapshot.get(),
                        &close_tab.get(),
                    )))
                })
                .on_press(move || {
                    note_close(note, open);
                })
                .px(px(5.0))
                .py(px(4.0))
                .rounded(px(7.0))
                .child(text("×").text_size(px(12.0)).text_color(MUTED)),
        )
}

pub(super) fn note_close(note: NoteUi, open: nekooffice_docs::OpenId) {
    if note.history_close_blocked() {
        return;
    }
    if note.save_close_blocked() {
        return;
    }
    if note.history_open.get_untracked() && note.history_source_matches(open) {
        note.close_save_history();
    }
    if note.prompt_live_untracked() {
        return;
    }
    note.invalidate_open();
    note.invalidate_save_copy();
    let active_before = note.session.with(|session| session.active());
    let result = note.session.with(|session| session.begin_close_tab(open));
    match result {
        Ok(progress) => {
            note_close_prompt::handle_progress(note, progress, false, None, active_before)
        }
        Err(NoteError::PromptActive) => {}
        Err(NoteError::InputPending(_)) => {
            note.status.set(Some(IME_PENDING.to_owned()));
        }
        Err(_) => {}
    }
}
