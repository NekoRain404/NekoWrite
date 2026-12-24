//! Modal confirmation for permanent deletion from the recycle bin.

use nekooffice_localization::MessageId;
use nsh_base::{button, dialog};
use nsh_core::prelude::*;

use super::copy::TrashMessage;
use crate::note::{BORDER, NoteUi, PANEL, TEXT};

pub(super) fn cancel_delete(note: NoteUi) {
    if note.trash_working.get_untracked()
        || note
            .view
            .get_untracked()
            .active_doc
            .as_ref()
            .is_some_and(|doc| doc.input_pending)
    {
        return;
    }
    note.trash_confirm_delete.set(None);
    note.trash_delete_name.set(None);
}

pub(super) fn delete_dialog(note: NoteUi) -> impl IntoElement {
    let snapshot = note.locale_snapshot;
    let name = note.trash_delete_name.get_untracked().unwrap_or_default();
    let title = TrashMessage::with(MessageId::TrashDeleteTitle, name.clone());
    let description = TrashMessage::plain(MessageId::TrashDeleteDescription);
    let confirm_label = TrashMessage::plain(MessageId::TrashDeleteConfirm);
    let cancel_label = TrashMessage::plain(MessageId::TrashCancel);
    let label = title.render(&snapshot.get_untracked());
    let cancel_note = note;
    let confirm_note = note;
    dialog()
        .test_id("trash-delete-dialog")
        .label(label)
        .animation(ModalAnimation::None)
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .on_cancel(move || cancel_delete(cancel_note))
        .on_press(move || {})
        .focusable(false)
        .child(
            overlay()
                .inset_0()
                .test_id("trash-delete-backdrop")
                .focusable(false)
                .on_press(move || cancel_delete(cancel_note)),
        )
        .child(
            overlay()
                .inset_0()
                .pointer_events(PointerEvents::BoxNone)
                .flex_col()
                .items_center()
                .pt(px(168.0))
                .px(px(24.0))
                .child(
                    view()
                        .w_full()
                        .max_w(px(440.0))
                        .flex_col()
                        .gap(px(8.0))
                        .p(px(12.0))
                        .rounded(px(10.0))
                        .border_1()
                        .border_color(BORDER)
                        .bg(PANEL)
                        .focusable(false)
                        .on_press(move || {})
                        .child(
                            text(move || title.render(&snapshot.get()))
                                .test_id("trash-delete-title")
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(TEXT),
                        )
                        .child(
                            text(move || description.render(&snapshot.get()))
                                .test_id("trash-delete-description")
                                .text_size(px(12.0))
                                .text_color(TEXT),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .child(
                                    button()
                                        .test_id("trash-delete-confirm")
                                        .disabled(move || {
                                            let _ = confirm_note.view.get();
                                            confirm_note.trash_working.get()
                                                || confirm_note
                                                    .view
                                                    .get_untracked()
                                                    .active_doc
                                                    .as_ref()
                                                    .is_some_and(|doc| doc.input_pending)
                                        })
                                        .on_press(move || confirm_note.confirm_trash_delete())
                                        .child(
                                            text(move || confirm_label.render(&snapshot.get()))
                                                .text_size(px(12.0))
                                                .text_color(TEXT),
                                        ),
                                )
                                .child(
                                    button()
                                        .test_id("trash-delete-cancel")
                                        .disabled(move || {
                                            let _ = cancel_note.view.get();
                                            cancel_note.trash_working.get()
                                                || cancel_note
                                                    .view
                                                    .get_untracked()
                                                    .active_doc
                                                    .as_ref()
                                                    .is_some_and(|doc| doc.input_pending)
                                        })
                                        .on_press(move || cancel_delete(cancel_note))
                                        .child(
                                            text(move || cancel_label.render(&snapshot.get()))
                                                .text_size(px(12.0))
                                                .text_color(TEXT),
                                        ),
                                ),
                        ),
                ),
        )
}
