//! TeX Save a copy button, availability and localized feedback rendering.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use crate::selector::text_for;

use super::tex_copy::{TexCopyFeedback, TexCopyPhase};
use super::{BORDER, CLOSE_SAVE_PENDING, NoteUi, PANEL, TEXT};

pub(crate) fn save_copy_button(note: NoteUi) -> impl IntoElement {
    let action = note;
    button()
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .test_id("tex-save-copy")
        .disabled(move || !note.tex_copy_available())
        .accessibility_label(move || {
            Some(SharedString::from(text_for(
                &note.locale_snapshot.get(),
                Message::new(MessageId::TexCopyAction),
            )))
        })
        .on_press(move || action.begin_tex_copy())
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
                    Message::new(MessageId::TexCopyAction),
                )
            })
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT),
        )
}

pub(crate) fn copy_feedback(note: NoteUi) -> impl IntoElement {
    let snapshot = note.locale_snapshot;
    view()
        .flex_col()
        .gap(px(4.0))
        .w_full()
        .min_w(px(0.0))
        .child(when(
            move || note.tex_copy_phase() == TexCopyPhase::DialogPending,
            move || {
                view().w_full().min_w(px(0.0)).child(
                    text(move || {
                        text_for(&snapshot.get(), Message::new(MessageId::TexCopyPending))
                    })
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-save-copy-pending"),
                )
            },
        ))
        .child(when(
            move || note.tex_copy_phase() == TexCopyPhase::WorkerRunning,
            move || {
                view().w_full().min_w(px(0.0)).child(
                    text(move || {
                        text_for(&snapshot.get(), Message::new(MessageId::TexCopyRunning))
                    })
                    .w_full()
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("tex-save-copy-running"),
                )
            },
        ))
        .child(when(
            move || note.tex_copy_error_id().is_some(),
            move || feedback_line("tex-save-copy-error", move || note.tex_copy_error_text()),
        ))
        .child(when(
            move || note.tex_copy_status_id().is_some(),
            move || feedback_line("tex-save-copy-status", move || note.tex_copy_status_text()),
        ))
}

fn feedback_line(
    id: &'static str,
    value: impl Fn() -> Option<String> + Copy + 'static,
) -> impl IntoElement {
    view().w_full().min_w(px(0.0)).child(
        text(move || value().unwrap_or_default())
            .w_full()
            .min_w(px(0.0))
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT)
            .test_id(id),
    )
}

impl NoteUi {
    pub(crate) fn tex_copy_phase(&self) -> TexCopyPhase {
        self.tex_copy.with(|ui| ui.phase.get())
    }

    pub(crate) fn tex_copy_pending(&self) -> bool {
        matches!(
            self.tex_copy_phase(),
            TexCopyPhase::DialogPending | TexCopyPhase::WorkerRunning
        )
    }

    pub(crate) fn tex_copy_pending_untracked(&self) -> bool {
        self.tex_copy.with(|ui| {
            matches!(
                ui.phase.get_untracked(),
                TexCopyPhase::DialogPending | TexCopyPhase::WorkerRunning
            )
        })
    }

    pub(crate) fn tex_copy_available_inner(&self, untracked: bool) -> bool {
        let active = if untracked {
            self.view.get_untracked().active_tex
        } else {
            self.view.get().active_tex
        };
        let Some(active) = active else {
            return false;
        };
        if active.reconciling || active.input_pending {
            return false;
        }
        let save_pending = if untracked {
            self.save_pending_untracked()
        } else {
            self.save_pending()
        };
        if save_pending {
            return false;
        }
        if untracked {
            !(self.prompt_live_untracked()
                || self.open_pending.get_untracked()
                || self.save_copy_pending_untracked()
                || self.history_restore_pending.get_untracked()
                || self.trash_reservation_active()
                || self.file_lease_busy_untracked())
        } else {
            !(self.prompt_live()
                || self.open_pending.get()
                || self.save_copy_pending()
                || self.history_restore_pending.get()
                || !self.trash_reservations.get().is_empty()
                || self.file_lease_busy())
        }
    }

    pub(crate) fn tex_copy_available(&self) -> bool {
        self.tex_copy_available_inner(false)
    }

    pub(crate) fn tex_copy_available_untracked(&self) -> bool {
        self.tex_copy_available_inner(true)
    }

    pub(crate) fn tex_copy_status_id(&self) -> Option<MessageId> {
        self.tex_copy.with(|ui| ui.status.get())
    }

    pub(crate) fn tex_copy_error_id(&self) -> Option<MessageId> {
        self.tex_copy.with(|ui| ui.error.get())
    }

    pub(crate) fn tex_copy_status_text(&self) -> Option<String> {
        let id = self.tex_copy_status_id()?;
        Some(text_for(&self.locale_snapshot.get(), Message::new(id)))
    }

    pub(crate) fn tex_copy_error_text(&self) -> Option<String> {
        let id = self.tex_copy_error_id()?;
        Some(text_for(&self.locale_snapshot.get(), Message::new(id)))
    }

    pub(crate) fn clear_tex_copy_result(&self) {
        let ui = self.tex_copy.with(|ui| *ui);
        ui.clear_result();
    }

    pub(crate) fn finish_tex_copy_result(&self, feedback: TexCopyFeedback) {
        let message = feedback.message();
        let is_status = matches!(feedback, TexCopyFeedback::Status(_));
        let ui = self.tex_copy.with(|ui| *ui);
        ui.context.with(|slot| *slot = None);
        ui.ticket.set(None);
        ui.status.set(is_status.then_some(message));
        ui.error.set((!is_status).then_some(message));
        ui.phase.set(TexCopyPhase::Result);
        if self.close_blocked.get_untracked().as_deref() == Some(CLOSE_SAVE_PENDING) {
            self.close_blocked.set(None);
        }
    }

    pub(crate) fn invalidate_tex_copy_dialog(&self) {
        let ui = self.tex_copy.with(|ui| *ui);
        if ui.phase.get_untracked() == TexCopyPhase::DialogPending {
            ui.context.with(|slot| {
                if let Some(context) = slot.as_mut() {
                    context.invalidated = true;
                }
            });
        }
    }
}
