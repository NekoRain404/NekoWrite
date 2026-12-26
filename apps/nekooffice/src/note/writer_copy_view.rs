//! Writer Save a copy button, availability and localized feedback rendering.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use crate::selector::text_for;

use super::writer_copy::{WriterCopyFeedback, WriterCopyPhase};
use super::{BORDER, CloseBlocked, NoteUi, PANEL, TEXT};

pub(crate) fn save_copy_button(note: NoteUi) -> impl IntoElement {
    let action = note;
    button()
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .test_id("writer-copy")
        .disabled(move || !note.writer_copy_available())
        .accessibility_label(move || {
            Some(SharedString::from(text_for(
                &note.locale_snapshot.get(),
                Message::new(MessageId::WriterCopy),
            )))
        })
        .on_press(move || action.begin_writer_copy())
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(7.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || {
                text_for(
                    &note.locale_snapshot.get(),
                    Message::new(MessageId::WriterCopy),
                )
            })
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT),
        )
}

pub(crate) fn copy_feedback(note: NoteUi) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .min_w(px(0.0))
        .child(when(
            move || note.writer_copy_phase() == WriterCopyPhase::DialogPending,
            move || phase_line(note, "writer-copy-pending", MessageId::WriterCopyPending),
        ))
        .child(when(
            move || note.writer_copy_phase() == WriterCopyPhase::WorkerRunning,
            move || phase_line(note, "writer-copy-running", MessageId::WriterCopyRunning),
        ))
        .child(when(
            move || note.writer_copy_error_id().is_some(),
            move || feedback_line("writer-copy-error", note, false),
        ))
        .child(when(
            move || note.writer_copy_status_id().is_some(),
            move || feedback_line("writer-copy-status", note, true),
        ))
}

fn phase_line(note: NoteUi, id: &'static str, message: MessageId) -> impl IntoElement {
    let snapshot = note.locale_snapshot;
    view().w_full().min_w(px(0.0)).child(
        text(move || text_for(&snapshot.get(), Message::new(message)))
            .w_full()
            .min_w(px(0.0))
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT)
            .test_id(id),
    )
}

fn feedback_line(id: &'static str, note: NoteUi, status: bool) -> impl IntoElement {
    let snapshot = note.locale_snapshot;
    view().w_full().min_w(px(0.0)).child(
        text(move || {
            let message = if status {
                note.writer_copy_status_id()
            } else {
                note.writer_copy_error_id()
            };
            message
                .map(|id| text_for(&snapshot.get(), Message::new(id)))
                .unwrap_or_default()
        })
        .w_full()
        .min_w(px(0.0))
        .whitespace_normal()
        .text_size(px(12.0))
        .text_color(TEXT)
        .test_id(id),
    )
}

impl NoteUi {
    pub(crate) fn clear_writer_copy_result(&self) {
        let ui = self.writer_copy.with(|ui| *ui);
        ui.clear_result();
    }

    pub(crate) fn finish_writer_copy_result(&self, feedback: WriterCopyFeedback) {
        let message = feedback.message();
        let is_status = matches!(feedback, WriterCopyFeedback::Status(_));
        let ui = self.writer_copy.with(|ui| *ui);
        ui.context.with(|slot| *slot = None);
        ui.ticket.set(None);
        ui.status.set(is_status.then_some(message));
        ui.error.set((!is_status).then_some(message));
        ui.phase.set(WriterCopyPhase::Result);
        if self.close_blocked.get_untracked() == Some(CloseBlocked::SaveInFlight) {
            self.close_blocked.set(None);
        }
    }

    pub(crate) fn invalidate_writer_copy_dialog(&self) {
        let ui = self.writer_copy.with(|ui| *ui);
        if ui.phase.get_untracked() == WriterCopyPhase::DialogPending {
            ui.context.with(|slot| {
                if let Some(context) = slot.as_mut() {
                    context.invalidated = true;
                }
            });
        }
    }
}
