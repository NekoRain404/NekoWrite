//! Save-history button and non-modal panel rendering.

use nsh_base::button;
use nsh_core::prelude::*;

use nekooffice_localization::Message;
use nekooffice_platform::save_history::{HistoryVersionState, HistoryVersionSummary};

use super::note_save_history_policy::*;
use super::{NoteUi, TEXT};
use crate::selector::text_for;

pub(crate) fn save_history_button(note: NoteUi) -> impl IntoElement {
    let action = note;
    button()
        .test_id("note-save-history")
        .element_ref(&note.save_history_button_ref)
        .disabled(move || note.save_history_disabled_reason().is_some())
        .accessibility_label(SAVE_HISTORY_LABEL)
        .on_press(move || action.begin_save_history())
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(super::BORDER)
        .bg(super::PANEL)
        .child(
            text(SAVE_HISTORY_LABEL)
                .text_size(px(12.0))
                .text_color(TEXT),
        )
}

pub(crate) fn save_history_warning(note: NoteUi) -> impl IntoElement {
    when(
        move || note.save_history_warning.get().is_some(),
        move || {
            text(move || {
                note.save_history_warning
                    .get()
                    .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                    .unwrap_or_default()
            })
            .min_w(px(0.0))
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT)
            .test_id("note-save-history-warning")
        },
    )
}

pub(crate) fn save_history_panel(note: NoteUi) -> impl IntoElement {
    let action = note;
    view()
        .test_id("note-save-history-panel")
        .label(HISTORY_PANEL_TITLE)
        .flex_col()
        .gap(px(6.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(super::BORDER)
        .bg(super::PANEL)
        .child(
            text(HISTORY_PANEL_TITLE)
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("note-save-history-title"),
        )
        .child(
            text(HISTORY_PANEL_DESCRIPTION)
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("note-save-history-description"),
        )
        .child(when(
            move || note.history_phase.get() == HistoryLoadPhase::Loading,
            move || {
                text(HISTORY_LOADING_TEXT)
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-history-loading")
            },
        ))
        .child(when(
            move || {
                let phase = note.history_phase.get();
                phase == HistoryLoadPhase::Unavailable
            },
            move || {
                view().flex_col().gap(px(4.0)).child(
                    text(move || {
                        note.save_history_load_error
                            .get()
                            .unwrap_or_else(|| HISTORY_UNAVAILABLE_TEXT.to_owned())
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-history-unavailable"),
                )
            },
        ))
        .child(when(
            move || note.history_phase.get() == HistoryLoadPhase::Error,
            move || {
                view()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        text(move || {
                            note.save_history_load_error
                                .get()
                                .unwrap_or_else(|| HISTORY_LOAD_FAILED_TEXT.to_owned())
                        })
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-save-history-error"),
                    )
                    .child(
                        button()
                            .test_id("note-save-history-retry")
                            .disabled(move || note.history_restore_pending.get())
                            .on_press(move || action.retry_save_history())
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(super::BORDER)
                            .bg(super::PANEL)
                            .child(
                                text(HISTORY_RETRY_LABEL)
                                    .text_size(px(12.0))
                                    .text_color(TEXT),
                            ),
                    )
            },
        ))
        .child(when(
            move || {
                note.history_phase.get() == HistoryLoadPhase::Ready
                    && note.history_versions.get().is_empty()
            },
            move || {
                text(HISTORY_EMPTY_TEXT)
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-history-empty")
            },
        ))
        .child(each(
            move || {
                note.history_versions
                    .get()
                    .into_iter()
                    .enumerate()
                    .collect::<Vec<_>>()
            },
            |(index, _entry): &(usize, HistoryVersionSummary)| *index,
            move |row, _| history_row(note, row),
        ))
        .child(when(
            move || note.history_phase.get() == HistoryLoadPhase::Ready,
            move || {
                view()
                    .flex_col()
                    .gap(px(4.0))
                    .child(when(
                        move || {
                            note.selected_history_entry()
                                .as_ref()
                                .is_some_and(HistoryVersionSummary::requires_confirmation)
                                && note.history_confirm.get()
                        },
                        move || {
                            text(HISTORY_CONFIRM_TEXT)
                                .text_size(px(12.0))
                                .text_color(TEXT)
                                .test_id("note-save-history-confirm")
                        },
                    ))
                    .child(
                        button()
                            .test_id("note-save-history-restore")
                            .element_ref(&note.history_primary_ref)
                            .disabled(move || note.history_restore_disabled_reason().is_some())
                            .on_press(move || action.begin_history_restore())
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(super::BORDER)
                            .bg(super::PANEL)
                            .child(
                                text(move || {
                                    restore_button_label(
                                        note.selected_history_entry().as_ref().is_some_and(
                                            HistoryVersionSummary::requires_confirmation,
                                        ),
                                        note.history_confirm.get(),
                                    )
                                })
                                .text_size(px(12.0))
                                .text_color(TEXT),
                            ),
                    )
            },
        ))
        .child(when(
            move || note.history_restore_pending.get(),
            move || {
                text(HISTORY_RESTORING_TEXT)
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-history-restore-pending")
            },
        ))
        .child(when(
            move || note.history_restore_error.get().is_some(),
            move || {
                text(move || note.history_restore_error.get().unwrap_or_default())
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-history-restore-error")
            },
        ))
        .child(when(
            move || note.save_history_status.get().is_some(),
            move || {
                text(move || note.save_history_status.get().unwrap_or_default())
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-history-status")
            },
        ))
        .child(
            button()
                .test_id("note-save-history-close")
                .element_ref(&note.history_close_ref)
                .disabled(move || note.history_restore_pending.get())
                .on_press(move || action.close_save_history())
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(super::BORDER)
                .bg(super::PANEL)
                .child(
                    text(HISTORY_CLOSE_LABEL)
                        .text_size(px(12.0))
                        .text_color(TEXT),
                ),
        )
}

fn history_row(note: NoteUi, row: ReadSignal<(usize, HistoryVersionSummary)>) -> impl IntoElement {
    let index = row.get_untracked().0;
    let selected = note.history_selected.get().is_some_and(|selection| {
        let (_, entry) = row.get_untracked();
        selection.document_key == entry.document_key && selection.version_id == entry.version_id
    });
    button()
        .test_id(&format!("note-save-history-row-{index}"))
        .disabled(move || note.history_restore_pending.get())
        .on_press(move || note.select_history_entry(index))
        .flex_col()
        .gap(px(2.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(super::BORDER)
        .bg(if selected {
            crate::startup_migration::SELECTED
        } else {
            super::PANEL
        })
        .child(
            text(move || {
                let (_, entry) = row.get();
                format!(
                    "Version {} · {} bytes · {} ms",
                    entry.sequence, entry.bytes_len, entry.captured_at_ms
                )
            })
            .text_size(px(12.0))
            .text_color(TEXT)
            .test_id(&format!("note-save-history-row-label-{index}")),
        )
        .child(
            text(move || {
                let (_, entry) = row.get();
                if entry.provenance
                    == nekooffice_platform::save_history::HistoryProvenance::CurrentDocument
                {
                    "Current document".to_owned()
                } else {
                    HISTORY_EARLIER_NOTICE.to_owned()
                }
            })
            .text_size(px(11.0))
            .text_color(TEXT)
            .test_id(&format!("note-save-history-row-provenance-{index}")),
        )
        .child(when(
            move || row.get().1.is_protected(),
            move || {
                text(move || {
                    let (_, entry) = row.get();
                    match entry.state {
                        HistoryVersionState::Unreconciled => HISTORY_UNRECONCILED_LABEL,
                        HistoryVersionState::Unique => HISTORY_PROTECTED_LABEL,
                        HistoryVersionState::Ordinary => "",
                    }
                })
                .text_size(px(11.0))
                .text_color(TEXT)
                .test_id(&format!("note-save-history-row-state-{index}"))
            },
        ))
}
