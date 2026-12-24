//! Modal confirmation dialogs for moving documents to the recycle bin.

use nekooffice_localization::MessageId;
use nsh_base::{button, dialog};
use nsh_core::prelude::*;

use super::{TrashTarget, active_input_pending, active_target};
use crate::note::{BORDER, NoteUi, PANEL, TEXT};
use crate::trash::copy::TrashMessage;

fn cancel_move_dialog(note: NoteUi) {
    if note.trash_reservation_active()
        || note.trash_working.get_untracked()
        || active_input_pending(&note)
    {
        return;
    }
    note.trash_confirm_move.set(None);
    note.trash_dirty.set(None);
}

pub(crate) fn trash_dialogs(note: NoteUi) -> impl IntoElement {
    let _ = note.locale_snapshot.get();
    view()
        .child(when(
            move || note.trash_confirm_move.get().is_some(),
            move || confirm_dialog(note),
        ))
        .child(when(
            move || note.trash_dirty.get().is_some(),
            move || dirty_dialog(note),
        ))
}

fn confirm_dialog(note: NoteUi) -> impl IntoElement {
    let Some(target) = note.trash_confirm_move.get_untracked() else {
        return view().into_element();
    };
    let snapshot = note.locale_snapshot;
    let title = TrashMessage::with(
        MessageId::TrashMoveConfirmTitle,
        target.display_name.clone(),
    );
    let scope = TrashMessage::plain(MessageId::TrashConfirmScope).render(&snapshot.get_untracked());
    let description = TrashMessage::with(MessageId::TrashMoveConfirmDescription, scope);
    let confirm = TrashMessage::plain(MessageId::TrashMoveConfirm);
    let cancel = TrashMessage::plain(MessageId::TrashCancel);
    let label = title.render(&snapshot.get_untracked());
    let cancel_note = note;
    let confirm_note = note;
    let cancel_backdrop = note;
    let action_target = target.clone();
    dialog()
        .test_id("trash-confirm-dialog")
        .label(label)
        .animation(ModalAnimation::None)
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .on_cancel(move || cancel_move_dialog(cancel_note))
        .on_press(move || {})
        .focusable(false)
        .child(
            overlay()
                .inset_0()
                .test_id("trash-confirm-backdrop")
                .focusable(false)
                .on_press(move || cancel_move_dialog(cancel_backdrop)),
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
                        .max_w(px(480.0))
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
                                .test_id("trash-confirm-title")
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(TEXT),
                        )
                        .child(
                            text(move || description.render(&snapshot.get()))
                                .test_id("trash-confirm-description")
                                .text_size(px(12.0))
                                .text_color(TEXT),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .child(
                                    button()
                                        .test_id("trash-confirm-move")
                                        .disabled(move || {
                                            let _ = confirm_note.view.get();
                                            confirm_note.trash_reservation_active()
                                                || confirm_note.trash_working.get()
                                                || confirm_note
                                                    .view
                                                    .get_untracked()
                                                    .active_doc
                                                    .as_ref()
                                                    .is_some_and(|doc| doc.input_pending)
                                        })
                                        .on_press(move || {
                                            confirm_move_now(confirm_note, &action_target)
                                        })
                                        .child(
                                            text(move || confirm.render(&snapshot.get()))
                                                .text_size(px(12.0))
                                                .text_color(TEXT),
                                        ),
                                )
                                .child(
                                    button()
                                        .test_id("trash-confirm-cancel")
                                        .disabled(move || {
                                            let _ = cancel_note.view.get();
                                            cancel_note
                                                .view
                                                .get_untracked()
                                                .active_doc
                                                .as_ref()
                                                .is_some_and(|doc| doc.input_pending)
                                        })
                                        .on_press(move || cancel_move_dialog(cancel_note))
                                        .child(
                                            text(move || cancel.render(&snapshot.get()))
                                                .text_size(px(12.0))
                                                .text_color(TEXT),
                                        ),
                                ),
                        ),
                ),
        )
        .into_element()
}

fn confirm_move_now(note: NoteUi, target: &TrashTarget) {
    let still_current = active_target(&note).is_some_and(|now| {
        now.open == target.open && now.revision == target.revision && !now.dirty
    });
    if !still_current {
        note.trash_confirm_move.set(None);
        if active_target(&note).is_some_and(|now| now.dirty) {
            note.trash_dirty.set(active_target(&note));
        } else {
            note.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashChangedBeforeMove)));
        }
        return;
    }
    note.confirm_move_now(target);
}

fn dirty_dialog(note: NoteUi) -> impl IntoElement {
    let Some(target) = note.trash_dirty.get_untracked() else {
        return view().into_element();
    };
    let snapshot = note.locale_snapshot;
    let title = TrashMessage::with(MessageId::TrashDirtyTitle, target.display_name.clone());
    let save = TrashMessage::plain(MessageId::TrashSaveAndMove);
    let discard = TrashMessage::plain(MessageId::TrashDiscardAndMove);
    let cancel = TrashMessage::plain(MessageId::TrashCancel);
    let label = title.render(&snapshot.get_untracked());
    let save_note = note;
    let discard_note = note;
    let cancel_note = note;
    let backdrop_note = note;
    let save_target = target.clone();
    let discard_target = target;
    dialog()
        .test_id("trash-dirty-dialog")
        .label(label)
        .animation(ModalAnimation::None)
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .on_cancel(move || cancel_move_dialog(cancel_note))
        .on_press(move || {})
        .focusable(false)
        .child(
            overlay()
                .inset_0()
                .test_id("trash-dirty-backdrop")
                .focusable(false)
                .on_press(move || cancel_move_dialog(backdrop_note)),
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
                        .max_w(px(480.0))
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
                                .test_id("trash-dirty-title")
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(TEXT),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .child(
                                    button()
                                        .test_id("trash-save-move")
                                        .disabled(move || {
                                            let _ = save_note.view.get();
                                            save_note.trash_reservation_active()
                                                || save_note.trash_working.get()
                                                || save_note
                                                    .view
                                                    .get_untracked()
                                                    .active_doc
                                                    .as_ref()
                                                    .is_some_and(|doc| doc.input_pending)
                                        })
                                        .on_press(move || save_note.save_and_move_now(&save_target))
                                        .child(
                                            text(move || save.render(&snapshot.get()))
                                                .text_size(px(12.0))
                                                .text_color(TEXT),
                                        ),
                                )
                                .child(
                                    button()
                                        .test_id("trash-discard-move")
                                        .disabled(move || {
                                            let _ = discard_note.view.get();
                                            discard_note.trash_reservation_active()
                                                || discard_note.trash_working.get()
                                                || discard_note
                                                    .view
                                                    .get_untracked()
                                                    .active_doc
                                                    .as_ref()
                                                    .is_some_and(|doc| doc.input_pending)
                                        })
                                        .on_press(move || {
                                            discard_note.discard_and_move_now(&discard_target)
                                        })
                                        .child(
                                            text(move || discard.render(&snapshot.get()))
                                                .text_size(px(12.0))
                                                .text_color(TEXT),
                                        ),
                                )
                                .child(
                                    button()
                                        .test_id("trash-dirty-cancel")
                                        .disabled(move || {
                                            let _ = cancel_note.view.get();
                                            cancel_note
                                                .view
                                                .get_untracked()
                                                .active_doc
                                                .as_ref()
                                                .is_some_and(|doc| doc.input_pending)
                                        })
                                        .on_press(move || cancel_move_dialog(cancel_note))
                                        .child(
                                            text(move || cancel.render(&snapshot.get()))
                                                .text_size(px(12.0))
                                                .text_color(TEXT),
                                        ),
                                ),
                        ),
                ),
        )
        .into_element()
}
