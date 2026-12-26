//! Memory-only LaTeX source editor. It offers source input and model-owned
//! undo/redo only; note save, search, rename and history controls never enter
//! this panel.

use nekooffice_docs::OpenId;
use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::{element::input, prelude::*};

use crate::selector::text_for;

use super::{
    ActiveTexView, BORDER, CompositionOutcome, EditOutcome, HistoryOutcome, NoteError, NoteUi,
    PANEL, TEXT,
};

pub(crate) fn document_panel(note: NoteUi) -> impl IntoElement {
    view()
        .test_id("tex-document-panel")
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
                    .active_tex
                    .into_iter()
                    .map(|doc| (doc, reset))
                    .collect::<Vec<_>>()
            },
            |(doc, reset): &(ActiveTexView, u64)| (doc.open, *reset),
            move |doc, _| tex_editor_view(doc, note),
        ))
}

fn tex_editor_view(doc: ReadSignal<(ActiveTexView, u64)>, note: NoteUi) -> AnyElement {
    let open = doc.get_untracked().0.open;
    let Some(generation) = note.session.with(|session| session.mount_editor(open)) else {
        return view().into_element();
    };
    let change_note = note;
    let composition_note = note;
    let undo_note = note;
    let redo_note = note;
    view()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .flex_col()
        .gap(px(6.0))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .min_w(px(0.0))
                .child(when(
                    move || {
                        let doc = doc.get().0;
                        !doc.target_bound && !doc.reconciling
                    },
                    move || {
                        text(move || {
                            text_for(
                                &note.locale_snapshot.get(),
                                Message::new(MessageId::TexSourceBadge),
                            )
                        })
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("tex-source-badge")
                    },
                ))
                .child(
                    text(move || {
                        let doc = doc.get().0;
                        let id = super::note_editor::status_message(
                            doc.input_pending,
                            doc.reconciling,
                            doc.target_bound,
                            doc.dirty,
                        );
                        text_for(&note.locale_snapshot.get(), Message::new(id))
                    })
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-dirty-status"),
                )
                .child(
                    button()
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .test_id("tex-undo")
                        .disabled(move || undo_note.tex_history_disabled(open, false))
                        .accessibility_label(move || {
                            Some(SharedString::from(text_for(
                                &undo_note.locale_snapshot.get(),
                                Message::new(MessageId::TexUndo),
                            )))
                        })
                        .on_press(move || undo_note.tex_history(open, generation, false))
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(7.0))
                        .border_1()
                        .border_color(BORDER)
                        .child(
                            text(move || {
                                text_for(
                                    &note.locale_snapshot.get(),
                                    Message::new(MessageId::TexUndo),
                                )
                            })
                            .whitespace_normal()
                            .text_size(px(12.0))
                            .text_color(TEXT),
                        ),
                )
                .child(
                    button()
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .test_id("tex-redo")
                        .disabled(move || redo_note.tex_history_disabled(open, true))
                        .accessibility_label(move || {
                            Some(SharedString::from(text_for(
                                &redo_note.locale_snapshot.get(),
                                Message::new(MessageId::TexRedo),
                            )))
                        })
                        .on_press(move || redo_note.tex_history(open, generation, true))
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(7.0))
                        .border_1()
                        .border_color(BORDER)
                        .child(
                            text(move || {
                                text_for(
                                    &note.locale_snapshot.get(),
                                    Message::new(MessageId::TexRedo),
                                )
                            })
                            .whitespace_normal()
                            .text_size(px(12.0))
                            .text_color(TEXT),
                        ),
                )
                .child(super::tex_save_view::save_button(note))
                .child(super::tex_copy_view::save_copy_button(note)),
        )
        .child(save_feedback(note))
        .child(super::tex_copy_view::copy_feedback(note))
        .child(super::tex_project_view::tab_panel(note, doc))
        .child(super::tex_outline_view::outline_section(note))
        .child(when(
            move || note.edit_error.get(),
            move || {
                view().w_full().min_w(px(0.0)).child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::NoteEditRejected),
                        )
                    })
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-edit-error"),
                )
            },
        ))
        .child(
            scroll().flex_1().min_h(px(60.0)).w_full().child(
                input()
                    .test_id("tex-editor")
                    .element_ref(&note.editor_ref)
                    .label(move || {
                        SharedString::from(text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::TexEditorLabel),
                        ))
                    })
                    .multiline(true)
                    .value(move || note.editor_text.get())
                    .p(px(10.0))
                    .min_h(px(120.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(BORDER)
                    .on_change(move |text: &str| {
                        tex_editor_changed(change_note, open, generation, text);
                    })
                    .on_composition_change(move |event: &Composition| {
                        tex_editor_composition(composition_note, open, generation, event.composing);
                    }),
            ),
        )
        .into_element()
}

fn tex_editor_changed(note: NoteUi, open: OpenId, generation: u64, text: &str) {
    let token = note.session.with(|session| session.pending_token(open));
    let result = note
        .session
        .with(|session| session.tex_edit(open, generation, token, text));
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

fn tex_editor_composition(note: NoteUi, open: OpenId, generation: u64, composing: bool) {
    if composing {
        let result = note
            .session
            .with(|session| session.tex_composition_started(open, generation));
        match result {
            Ok(CompositionOutcome::Started(_)) | Ok(CompositionOutcome::AlreadyPending) => {
                note.edit_error.set(false);
                note.sync();
            }
            Ok(_) => note.sync(),
            Err(NoteError::StaleEditor) | Err(NoteError::PromptBlocksEdit) => {}
            Err(_) => note.restore_editor_text(),
        }
    } else {
        let token = note.session.with(|session| session.pending_token(open));
        let result = note
            .session
            .with(|session| session.tex_composition_ended(open, generation, token));
        match result {
            Ok(_) => note.sync(),
            Err(NoteError::StaleEditor) | Err(NoteError::PromptBlocksEdit) => {}
            Err(_) => note.restore_editor_text(),
        }
    }
}

impl NoteUi {
    pub(crate) fn tex_history_disabled(&self, open: OpenId, redo: bool) -> bool {
        let view = self.view.get();
        let Some(doc) = view.active_tex.as_ref() else {
            return true;
        };
        let can = if redo { doc.can_redo } else { doc.can_undo };
        !can || doc.open != open || doc.input_pending || view.prompt.is_some()
    }

    pub(crate) fn tex_history_shortcut(&self, redo: bool) {
        let target = self.session.with(|session| {
            let open = session.workspace.active_document()?;
            let generation = session.tex_tabs.get(&open)?.generation;
            Some((open, generation))
        });
        let Some((open, generation)) = target else {
            return;
        };
        if self.trash_reservation_active() {
            self.set_trash_busy_status();
            return;
        }
        self.tex_history(open, generation, redo);
    }

    pub(crate) fn tex_history(&self, open: OpenId, generation: u64, redo: bool) {
        let outcome = self.session.with(|session| {
            if redo {
                session.tex_redo(open, generation)
            } else {
                session.tex_undo(open, generation)
            }
        });
        if matches!(outcome, HistoryOutcome::Applied { .. }) {
            self.clear_save_result();
            self.sync();
        }
    }
}

fn feedback_line(
    id: &'static str,
    value: impl Fn() -> Option<String> + Copy + 'static,
) -> impl IntoElement {
    when(
        move || value().is_some(),
        move || {
            view().w_full().min_w(px(0.0)).child(
                text(move || value().unwrap_or_default())
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id(id),
            )
        },
    )
}

fn save_feedback(note: NoteUi) -> impl IntoElement {
    let snapshot = note.locale_snapshot;
    view()
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .min_w(px(0.0))
        .child(when(
            move || note.save_phase.get() == super::SavePhase::DialogPending,
            move || {
                view().w_full().min_w(px(0.0)).child(
                    text(move || {
                        text_for(&snapshot.get(), Message::new(MessageId::TexSavePending))
                    })
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-save-pending"),
                )
            },
        ))
        .child(when(
            move || note.save_phase.get() == super::SavePhase::WorkerRunning,
            move || {
                view().w_full().min_w(px(0.0)).child(
                    text(move || {
                        text_for(&snapshot.get(), Message::new(MessageId::TexSaveRunning))
                    })
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-save-running"),
                )
            },
        ))
        .child(feedback_line("tex-save-error", move || {
            note.tex_save_error_text()
        }))
        .child(feedback_line("tex-save-status", move || {
            note.tex_save_status_text()
        }))
        .child(feedback_line("tex-save-reason", move || {
            note.tex_save_reason_text()
        }))
}
