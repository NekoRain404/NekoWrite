//! Save-copy progress lines rendered inside the shared close prompt.

use nekooffice_docs::{OpenId, PromptToken};
use nekooffice_localization::{Message, MessageId};
use nsh_core::prelude::*;

use super::save_copy::SaveCopyPhase;
use super::{NoteUi, TEXT};
use crate::selector::text_for;

pub(super) fn prompt_copy_line(
    test_id: &'static str,
    value: impl Fn() -> String + 'static,
) -> impl IntoElement {
    view().child(
        text(value)
            .min_w(px(0.0))
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT)
            .test_id(test_id),
    )
}

pub(super) fn prompt_copy_feedback(
    note: NoteUi,
    token: PromptToken,
    open: OpenId,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(4.0))
        .child(when(
            move || note.prompt_copy_phase(token, open) == Some(SaveCopyPhase::DialogPending),
            move || {
                prompt_copy_line("note-close-save-copy-pending", move || {
                    text_for(
                        &note.locale_snapshot.get(),
                        Message::new(MessageId::NoteSaveCopyPending),
                    )
                })
            },
        ))
        .child(when(
            move || note.prompt_copy_phase(token, open) == Some(SaveCopyPhase::WorkerRunning),
            move || {
                prompt_copy_line("note-close-save-copy-running", move || {
                    text_for(
                        &note.locale_snapshot.get(),
                        Message::new(MessageId::NoteSaveCopyRunning),
                    )
                })
            },
        ))
        .child(when(
            move || {
                note.prompt_copy_phase(token, open) == Some(SaveCopyPhase::Result)
                    && note.save_copy_prompt_status.get().is_some()
            },
            move || {
                prompt_copy_line("note-close-save-copy-status", move || {
                    note.save_copy_prompt_status
                        .get()
                        .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                        .unwrap_or_default()
                })
            },
        ))
        .child(when(
            move || {
                note.prompt_copy_phase(token, open) == Some(SaveCopyPhase::Result)
                    && note.save_copy_prompt_error.get().is_some()
            },
            move || {
                prompt_copy_line("note-close-save-copy-error", move || {
                    note.save_copy_prompt_error
                        .get()
                        .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                        .unwrap_or_default()
                })
            },
        ))
}
