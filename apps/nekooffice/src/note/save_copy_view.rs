//! Save-copy controls rendered from live locale snapshots.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use super::save_copy::SaveCopyPhase;
use super::{NoteUi, TEXT};
use crate::selector::text_for;

pub(crate) fn save_copy_controls(note: NoteUi) -> impl IntoElement {
    when(
        move || !note.prompt_live(),
        move || active_save_copy_controls(note),
    )
}

fn active_save_copy_controls(note: NoteUi) -> impl IntoElement {
    let action = note;
    view()
        .flex_col()
        .gap(px(4.0))
        .min_w(px(0.0))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .min_w(px(0.0))
                .child(
                    button()
                        .test_id("note-save-copy")
                        .disabled(move || note.save_copy_button_disabled())
                        .accessibility_label(move || {
                            Some(SharedString::from(text_for(
                                &note.locale_snapshot.get(),
                                Message::new(MessageId::NoteSaveCopyAction),
                            )))
                        })
                        .on_press(move || action.begin_save_copy())
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(super::BORDER)
                        .bg(super::PANEL)
                        .child(
                            text(move || {
                                text_for(
                                    &note.locale_snapshot.get(),
                                    Message::new(MessageId::NoteSaveCopyAction),
                                )
                            })
                            .min_w(px(0.0))
                            .whitespace_normal()
                            .text_size(px(12.0))
                            .text_color(TEXT),
                        ),
                ),
        )
        .child(when(
            move || note.save_copy_phase.get() == SaveCopyPhase::DialogPending,
            move || {
                view().child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::NoteSaveCopyPending),
                        )
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-copy-pending"),
                )
            },
        ))
        .child(when(
            move || note.save_copy_phase.get() == SaveCopyPhase::WorkerRunning,
            move || {
                view().child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::NoteSaveCopyRunning),
                        )
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-copy-running"),
                )
            },
        ))
        .child(when(
            move || {
                note.save_copy_phase.get() == SaveCopyPhase::Result
                    && note.save_copy_status.get().is_some()
            },
            move || {
                view().child(
                    text(move || {
                        note.save_copy_status
                            .get()
                            .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                            .unwrap_or_default()
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-copy-status"),
                )
            },
        ))
        .child(when(
            move || {
                note.save_copy_phase.get() == SaveCopyPhase::Result
                    && note.save_copy_error.get().is_some()
            },
            move || {
                view().child(
                    text(move || {
                        note.save_copy_error
                            .get()
                            .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                            .unwrap_or_default()
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-copy-error"),
                )
            },
        ))
}
