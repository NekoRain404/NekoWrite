//! Source editor, IME/composition events, save-disabled reason and the plain
//! memory output for the active in-memory note.

use nekooffice_docs::OpenId;
use nsh_base::button;
use nsh_core::{element::input, prelude::*};

use super::open_flow::OPEN_COPY_NOTICE;
use super::{
    ActiveNoteView, BORDER, CLEAN_STATUS, COMPOSING_STATUS, CompositionOutcome, DIRTY_STATUS,
    EDIT_ERROR, EDITOR_LABEL, EDITOR_PLACEHOLDER, EditOutcome, MEMORY_SOURCE_TITLE, NoteError,
    NoteUi, PANEL, SAVE_LABEL, SAVE_REASON, TEXT,
};

pub(crate) fn document_panel(note: NoteUi) -> impl IntoElement {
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
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(move || doc.get().0.title)
                        .text_size(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(TEXT)
                        .test_id("note-doc-title"),
                )
                .child(
                    text(move || {
                        let doc = doc.get().0;
                        if doc.input_pending {
                            COMPOSING_STATUS
                        } else if doc.dirty {
                            DIRTY_STATUS
                        } else {
                            CLEAN_STATUS
                        }
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-dirty-status"),
                )
                .child(
                    text(move || format!("Revision {}", doc.get().0.revision.get()))
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-revision"),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    button()
                        .test_id("note-save")
                        .disabled(true)
                        .accessibility_label(SAVE_LABEL)
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(BORDER)
                        .bg(PANEL)
                        .child(text(SAVE_LABEL).text_size(px(12.0)).text_color(TEXT)),
                )
                .child(
                    text(SAVE_REASON)
                        .text_size(px(11.0))
                        .text_color(TEXT)
                        .test_id("note-save-reason"),
                ),
        )
        .child(super::save_copy::save_copy_controls(note))
        .child(when(
            move || doc.get().0.opened_copy,
            move || {
                view().child(
                    text(OPEN_COPY_NOTICE)
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-open-copy-notice"),
                )
            },
        ))
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .flex_col()
                    .gap(px(8.0))
                    .child(when(
                        move || note.edit_error.get(),
                        move || {
                            view().child(
                                text(EDIT_ERROR)
                                    .text_size(px(12.0))
                                    .text_color(TEXT)
                                    .test_id("note-edit-error"),
                            )
                        },
                    ))
                    .child(
                        input()
                            .test_id("note-editor")
                            .label(EDITOR_LABEL)
                            .placeholder(EDITOR_PLACEHOLDER)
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
                                text(MEMORY_SOURCE_TITLE)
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

fn editor_changed(note: NoteUi, open: OpenId, generation: u64, text: &str) {
    let token = note.session.with(|session| session.pending_token(open));
    let result = note
        .session
        .with(|session| session.edit_from_editor(open, generation, token, text));
    match result {
        Ok(EditOutcome::Applied { .. }) => {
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
