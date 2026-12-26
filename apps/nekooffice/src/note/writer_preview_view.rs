//! Writer read-only document panel.

use nekooffice_localization::{Message, MessageId};
use nsh_core::prelude::*;

use crate::selector::text_for;

use super::{BORDER, MUTED, NoteUi, PANEL, TEXT};

pub(crate) fn document_panel(note: NoteUi) -> impl IntoElement {
    let copy_note = note;
    let close_note = note;
    view()
        .test_id("writer-preview-panel")
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::WriterPreviewBadge),
                        )
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("writer-preview-badge"),
                )
                .child(
                    text(move || {
                        note.view
                            .get()
                            .active_writer
                            .map(|active| match active.format {
                                nekooffice_writer::DocFileFormat::Docx => "DOCX",
                                nekooffice_writer::DocFileFormat::Odt => "ODT",
                            })
                            .unwrap_or_default()
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("writer-preview-format"),
                )
                .child(
                    text(move || {
                        note.view
                            .get()
                            .active_writer
                            .map(|active| active.title)
                            .unwrap_or_default()
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("writer-preview-title"),
                ),
        )
        .child(
            text(move || {
                text_for(
                    &note.locale_snapshot.get(),
                    Message::new(MessageId::WriterPreviewNotice),
                )
            })
            .min_w(px(0.0))
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(MUTED)
            .test_id("writer-preview-notice"),
        )
        .child(
            scroll().flex_1().min_h(px(80.0)).w_full().child(
                text(move || {
                    note.view
                        .get()
                        .active_writer
                        .map(|active| active.preview)
                        .unwrap_or_default()
                })
                .min_w(px(0.0))
                .whitespace_normal()
                .text_size(px(13.0))
                .text_color(TEXT)
                .test_id("writer-preview-text"),
            ),
        )
        .child(when(
            move || {
                note.view
                    .get()
                    .active_writer
                    .is_some_and(|active| active.truncated)
            },
            move || {
                view().child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::WriterPreviewTruncated),
                        )
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("writer-preview-truncated"),
                )
            },
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(super::writer_copy_view::save_copy_button(copy_note))
                .child(
                    nsh_base::button()
                        .test_id("writer-preview-close")
                        .on_press(move || {
                            if let Some(active) = close_note.view.get_untracked().active_writer {
                                super::note_tabs_chip::note_close(close_note, active.open);
                            }
                        })
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(7.0))
                        .border_1()
                        .border_color(BORDER)
                        .bg(PANEL)
                        .child(
                            text(move || {
                                text_for(
                                    &close_note.locale_snapshot.get(),
                                    Message::new(MessageId::Close),
                                )
                            })
                            .text_size(px(12.0))
                            .text_color(TEXT),
                        ),
                ),
        )
        .child(super::writer_copy_view::copy_feedback(note))
}
