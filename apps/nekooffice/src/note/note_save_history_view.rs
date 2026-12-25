//! Save-history button and non-modal panel rendering.

use nsh_base::button;
use nsh_core::prelude::*;

use nekooffice_localization::{Message, MessageId};
use nekooffice_platform::save_history::{HistoryVersionState, HistoryVersionSummary};

use super::note_save_history_policy::*;
use super::{NoteUi, TEXT};
use crate::selector::text_for;

fn history_text(note: NoteUi, id: MessageId) -> String {
    text_for(&note.locale_snapshot.get(), Message::new(id))
}

pub(crate) fn save_history_button(note: NoteUi) -> impl IntoElement {
    let action = note;
    button()
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .test_id("note-save-history")
        .element_ref(&note.save_history_button_ref)
        .disabled(move || note.save_history_disabled_reason().is_some())
        .accessibility_label(move || {
            Some(SharedString::from(history_text(note, SAVE_HISTORY_LABEL)))
        })
        .on_press(move || action.begin_save_history())
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(super::BORDER)
        .bg(super::PANEL)
        .child(
            text(move || history_text(note, SAVE_HISTORY_LABEL))
                .whitespace_normal()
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
        .label(move || SharedString::from(history_text(note, HISTORY_PANEL_TITLE)))
        .flex_col()
        .gap(px(6.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(super::BORDER)
        .bg(super::PANEL)
        .child(
            text(move || history_text(note, HISTORY_PANEL_TITLE))
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("note-save-history-title"),
        )
        .child(
            text(move || history_text(note, HISTORY_PANEL_DESCRIPTION))
                .min_w(px(0.0))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("note-save-history-description"),
        )
        .child(when(
            move || note.history_phase.get() == HistoryLoadPhase::Loading,
            move || {
                text(move || history_text(note, HISTORY_LOADING_TEXT))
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
                            .map(|id| history_text(note, id))
                            .unwrap_or_else(|| history_text(note, HISTORY_UNAVAILABLE_TEXT))
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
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
                                .map(|id| history_text(note, id))
                                .unwrap_or_else(|| history_text(note, HISTORY_LOAD_FAILED_TEXT))
                        })
                        .min_w(px(0.0))
                        .whitespace_normal()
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
                                text(move || history_text(note, HISTORY_RETRY_LABEL))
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
                text(move || history_text(note, HISTORY_EMPTY_TEXT))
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
                            text(move || history_text(note, HISTORY_CONFIRM_TEXT))
                                .min_w(px(0.0))
                                .whitespace_normal()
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
                                    history_text(
                                        note,
                                        restore_button_label(
                                            note.selected_history_entry().as_ref().is_some_and(
                                                HistoryVersionSummary::requires_confirmation,
                                            ),
                                            note.history_confirm.get(),
                                        ),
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
                text(move || history_text(note, HISTORY_RESTORING_TEXT))
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-history-restore-pending")
            },
        ))
        .child(when(
            move || note.history_restore_error.get().is_some(),
            move || {
                text(move || {
                    note.history_restore_error
                        .get()
                        .map(|id| history_text(note, id))
                        .unwrap_or_default()
                })
                .min_w(px(0.0))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("note-save-history-restore-error")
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
                    text(move || history_text(note, HISTORY_CLOSE_LABEL))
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
                let sequence = entry.sequence.to_string();
                let bytes = entry.bytes_len.to_string();
                let captured_at_ms = entry.captured_at_ms.to_string();
                text_for(
                    &note.locale_snapshot.get(),
                    Message::with_texts(
                        MessageId::NoteSaveHistoryVersionRow,
                        &[
                            ("sequence", &sequence),
                            ("bytes", &bytes),
                            ("captured_at_ms", &captured_at_ms),
                        ],
                    ),
                )
            })
            .min_w(px(0.0))
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT)
            .test_id(&format!("note-save-history-row-label-{index}")),
        )
        .child(
            text(move || {
                let (_, entry) = row.get();
                let id = if entry.provenance
                    == nekooffice_platform::save_history::HistoryProvenance::CurrentDocument
                {
                    MessageId::NoteSaveHistoryCurrentDocument
                } else {
                    HISTORY_EARLIER_NOTICE
                };
                history_text(note, id)
            })
            .min_w(px(0.0))
            .whitespace_normal()
            .text_size(px(11.0))
            .text_color(TEXT)
            .test_id(&format!("note-save-history-row-provenance-{index}")),
        )
        .child(when(
            move || row.get().1.is_protected(),
            move || {
                text(move || {
                    let (_, entry) = row.get();
                    let id = match entry.state {
                        HistoryVersionState::Unreconciled => HISTORY_UNRECONCILED_LABEL,
                        HistoryVersionState::Unique => HISTORY_PROTECTED_LABEL,
                        HistoryVersionState::Ordinary => return String::new(),
                    };
                    history_text(note, id)
                })
                .text_size(px(11.0))
                .text_color(TEXT)
                .test_id(&format!("note-save-history-row-state-{index}"))
            },
        ))
}
