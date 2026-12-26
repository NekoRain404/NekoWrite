//! Source editor, IME/composition events, save-disabled reason and the plain
//! memory output for the active in-memory note.

use nekooffice_docs::OpenId;
use nekooffice_localization::{Message, MessageId};
use nsh_core::{element::input, prelude::*};

use crate::selector::text_for;

use super::{
    ActiveNoteView, BORDER, CLEAN_BOUND_STATUS, CLEAN_STATUS, COMPOSING_STATUS, CompositionOutcome,
    DIRTY_BOUND_STATUS, DIRTY_STATUS, EditOutcome, NoteError, NoteUi, PANEL, RECONCILING_STATUS,
    TEXT,
};

pub(crate) fn document_panel(note: NoteUi) -> impl IntoElement {
    view()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .child(when(
            move || note.view.get().active_tex.is_some(),
            move || super::tex_editor::document_panel(note),
        ))
        .child(when(
            move || note.view.get().active_doc.is_some(),
            move || note_document_panel(note),
        ))
        .child(when(
            move || note.view.get().active_writer.is_some(),
            move || super::writer_preview_view::document_panel(note),
        ))
}

fn note_document_panel(note: NoteUi) -> impl IntoElement {
    view()
        .test_id("note-document-panel")
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(each(
            move || {
                let reset = note.editor_reset.get();
                note.view
                    .get()
                    .active_doc
                    .into_iter()
                    .map(|doc| (doc, reset))
                    .collect::<Vec<_>>()
            },
            |(doc, reset): &(ActiveNoteView, u64)| (doc.open, *reset),
            move |doc, _| editor_view(doc, note),
        ))
}

fn editor_view(doc: ReadSignal<(ActiveNoteView, u64)>, note: NoteUi) -> AnyElement {
    let open = doc.get_untracked().0.open;
    let Some(generation) = note.session.with(|session| session.mount_editor(open)) else {
        return view().into_element();
    };
    let change_note = note;
    let composition_note = note;
    view()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .flex_col()
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .w_full()
                .min_w(px(0.0))
                .items_center()
                .gap(px(8.0))
                .child(super::note_rename::rename_title_slot(note, open))
                .child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(dirty_status(&doc.get().0)),
                        )
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-dirty-status"),
                )
                .child(
                    text(move || {
                        let revision = doc.get().0.revision.get().to_string();
                        let message =
                            Message::with_text(MessageId::NoteRevision, "revision", revision);
                        text_for(&note.locale_snapshot.get(), message)
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-revision"),
                )
                .child(
                    view()
                        .max_w(px(320.0))
                        .min_w(px(0.0))
                        .child(super::note_trash_button(note)),
                ),
        )
        .child(super::save_controls(note))
        .child(super::save_copy::save_copy_controls(note))
        .child(super::save_history_warning(note))
        .child(when(
            move || note.rename_open.get().is_none(),
            move || super::note_history::history_controls(note, open, generation),
        ))
        .child(when(
            move || {
                let doc = doc.get().0;
                doc.opened_copy && !doc.target_bound && !doc.opened_disk
            },
            move || {
                view().child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::NoteOpenedCopyNotice),
                        )
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-open-copy-notice"),
                )
            },
        ))
        .child(when(
            move || doc.get().0.opened_disk,
            move || {
                view().child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::NoteOpenedDiskNotice),
                        )
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-open-disk-notice"),
                )
            },
        ))
        .child(
            scroll().flex_1().min_h(px(60.0)).w_full().child(
                view()
                    .flex_col()
                    .gap(px(8.0))
                    .child(when(
                        move || note.edit_error.get(),
                        move || {
                            view().child(
                                text(move || {
                                    text_for(
                                        &note.locale_snapshot.get(),
                                        Message::new(MessageId::NoteEditRejected),
                                    )
                                })
                                .min_w(px(0.0))
                                .whitespace_normal()
                                .text_size(px(12.0))
                                .text_color(TEXT)
                                .test_id("note-edit-error"),
                            )
                        },
                    ))
                    .child(
                        input()
                            .test_id("note-editor")
                            .element_ref(&note.editor_ref)
                            .label(move || {
                                SharedString::from(text_for(
                                    &note.locale_snapshot.get(),
                                    Message::new(MessageId::NoteEditorLabel),
                                ))
                            })
                            .placeholder(move || {
                                text_for(
                                    &note.locale_snapshot.get(),
                                    Message::new(MessageId::NoteEditorPlaceholder),
                                )
                            })
                            .multiline(true)
                            .value(move || note.editor_text.get())
                            .p(px(10.0))
                            .min_h(px(120.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(BORDER)
                            .on_change(move |text: &str| {
                                editor_changed(change_note, open, generation, text);
                            })
                            .on_composition_change(move |event: &Composition| {
                                editor_composition(
                                    composition_note,
                                    open,
                                    generation,
                                    event.composing,
                                );
                            }),
                    )
                    .child(
                        view()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                text(move || {
                                    let id = if doc.get().0.target_bound {
                                        MessageId::NoteDocumentSourceTitle
                                    } else {
                                        MessageId::NoteMemorySourceTitle
                                    };
                                    text_for(&note.locale_snapshot.get(), Message::new(id))
                                })
                                .min_w(px(0.0))
                                .whitespace_normal()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(TEXT)
                                .test_id("note-memory-source-title"),
                            )
                            .child(
                                text(move || doc.get().0.assembled)
                                    .text_size(px(13.0))
                                    .text_color(TEXT)
                                    .test_id("note-memory-source"),
                            ),
                    ),
            ),
        )
        .into_element()
}

pub(crate) fn status_message(
    input_pending: bool,
    reconciling: bool,
    target_bound: bool,
    dirty: bool,
) -> MessageId {
    if input_pending {
        COMPOSING_STATUS
    } else if reconciling {
        RECONCILING_STATUS
    } else if target_bound {
        if dirty {
            DIRTY_BOUND_STATUS
        } else {
            CLEAN_BOUND_STATUS
        }
    } else if dirty {
        DIRTY_STATUS
    } else {
        CLEAN_STATUS
    }
}

fn dirty_status(doc: &ActiveNoteView) -> MessageId {
    status_message(
        doc.input_pending,
        doc.reconciling,
        doc.target_bound,
        doc.dirty,
    )
}

fn editor_changed(note: NoteUi, open: OpenId, generation: u64, text: &str) {
    if note.trash_reservation_active() {
        note.sync();
        return;
    }
    let token = note.session.with(|session| session.pending_token(open));
    let result = note
        .session
        .with(|session| session.edit_from_editor(open, generation, token, text));
    match result {
        Ok(EditOutcome::Applied { .. }) => {
            note.clear_save_result();
            note.edit_error.set(false);
            note.sync();
        }
        Ok(EditOutcome::Unchanged) => {
            note.edit_error.set(false);
        }
        Err(NoteError::StaleEditor) | Err(NoteError::PromptBlocksEdit) => {
            note.restore_editor_text();
        }
        Err(_) => {
            note.edit_error.set(true);
            note.restore_editor_text();
        }
    }
}

fn editor_composition(note: NoteUi, open: OpenId, generation: u64, composing: bool) {
    if note.trash_reservation_active() {
        note.sync();
        return;
    }
    if composing {
        let result = note
            .session
            .with(|session| session.composition_started(open, generation));
        match result {
            Ok(CompositionOutcome::Started(_)) | Ok(CompositionOutcome::AlreadyPending) => {
                note.edit_error.set(false);
                note.sync();
            }
            Ok(_) => note.sync(),
            Err(NoteError::StaleEditor) | Err(NoteError::PromptBlocksEdit) => {}
            Err(_) => {
                note.restore_editor_text();
            }
        }
    } else {
        let token = note.session.with(|session| session.pending_token(open));
        let result = note
            .session
            .with(|session| session.composition_ended(open, generation, token));
        match result {
            Ok(_) => note.sync(),
            Err(NoteError::StaleEditor) | Err(NoteError::PromptBlocksEdit) => {}
            Err(NoteError::StaleInput(_)) => {
                note.edit_error.set(true);
                note.restore_editor_text();
            }
            Err(_) => {
                note.restore_editor_text();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_message_covers_all_six_editor_states() {
        assert_eq!(status_message(false, false, false, false), CLEAN_STATUS);
        assert_eq!(status_message(false, false, false, true), DIRTY_STATUS);
        assert_eq!(
            status_message(false, false, true, false),
            CLEAN_BOUND_STATUS
        );
        assert_eq!(status_message(false, false, true, true), DIRTY_BOUND_STATUS);
        assert_eq!(status_message(false, true, true, true), RECONCILING_STATUS);
        assert_eq!(status_message(true, true, true, true), COMPOSING_STATUS);
    }
}
