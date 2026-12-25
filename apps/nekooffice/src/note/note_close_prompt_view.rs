//! Save-copy progress lines rendered inside the shared close prompt.

use nekooffice_docs::{OpenId, PromptToken};
use nsh_core::prelude::*;

use super::save_copy::{SAVE_COPY_PENDING_TEXT, SAVE_COPY_RUNNING_TEXT, SaveCopyPhase};
use super::{NoteUi, TEXT};

pub(super) fn prompt_copy_line(
    test_id: &'static str,
    value: impl Fn() -> String + 'static,
) -> impl IntoElement {
    view().child(
        text(value)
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
                prompt_copy_line("note-close-save-copy-pending", || {
                    SAVE_COPY_PENDING_TEXT.to_owned()
                })
            },
        ))
        .child(when(
            move || note.prompt_copy_phase(token, open) == Some(SaveCopyPhase::WorkerRunning),
            move || {
                prompt_copy_line("note-close-save-copy-running", || {
                    SAVE_COPY_RUNNING_TEXT.to_owned()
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
                    note.save_copy_prompt_status.get().unwrap_or_default()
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
                    note.save_copy_prompt_error.get().unwrap_or_default()
                })
            },
        ))
}
