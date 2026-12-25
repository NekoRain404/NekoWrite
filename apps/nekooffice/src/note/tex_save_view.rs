//! TeX save button and localized feedback rendering.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use crate::selector::text_for;

use super::tex_save::{TexSaveControlState, TexSaveFeedback};
use super::{BORDER, CloseBlocked, NoteUi, PANEL, SavePhase, TEXT};

pub(crate) fn save_button(note: NoteUi) -> impl IntoElement {
    let action = note;
    button()
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .test_id("tex-save")
        .disabled(move || !note.tex_save_available())
        .accessibility_label(move || {
            Some(SharedString::from(text_for(
                &note.locale_snapshot.get(),
                Message::new(tex_save_action_id(note)),
            )))
        })
        .on_press(move || action.begin_tex_save())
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
                    Message::new(tex_save_action_id(note)),
                )
            })
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT),
        )
}

fn tex_save_action_id(note: NoteUi) -> MessageId {
    if note
        .view
        .get()
        .active_tex
        .as_ref()
        .is_some_and(|active| active.target_bound)
    {
        MessageId::TexSaveBoundAction
    } else {
        MessageId::TexSave
    }
}

impl NoteUi {
    pub(crate) fn tex_save_control_state_inner(&self, untracked: bool) -> TexSaveControlState {
        let active = if untracked {
            self.view.get_untracked().active_tex
        } else {
            self.view.get().active_tex
        };
        let Some(active) = active else {
            return TexSaveControlState::Blocked;
        };
        if active.reconciling {
            return TexSaveControlState::Reconciling;
        }
        let pending = if untracked {
            self.save_pending_untracked()
        } else {
            self.save_pending()
        };
        if pending {
            return TexSaveControlState::Pending;
        }
        let blocked = if untracked {
            self.prompt_live_untracked()
                || self.open_pending.get_untracked()
                || self.save_copy_pending_untracked()
                || self.history_restore_pending.get_untracked()
                || self.trash_reservation_active()
                || self.file_lease_busy_untracked()
                || active.input_pending
        } else {
            self.prompt_live()
                || self.open_pending.get()
                || self.save_copy_pending()
                || self.history_restore_pending.get()
                || !self.trash_reservations.get().is_empty()
                || self.file_lease_busy()
                || active.input_pending
        };
        if blocked {
            return TexSaveControlState::Blocked;
        }
        if active.target_bound {
            if !active.baseline_available {
                return TexSaveControlState::NoBaseline;
            }
            if !active.dirty {
                return TexSaveControlState::BoundClean;
            }
        }
        TexSaveControlState::Available
    }

    pub(crate) fn tex_save_control_state(&self) -> TexSaveControlState {
        self.tex_save_control_state_inner(false)
    }

    pub(crate) fn tex_save_available(&self) -> bool {
        self.tex_save_control_state() == TexSaveControlState::Available
    }

    pub(crate) fn tex_save_reason_text(&self) -> Option<String> {
        let id = match self.tex_save_control_state() {
            TexSaveControlState::BoundClean => MessageId::TexSaveBound,
            TexSaveControlState::NoBaseline => MessageId::TexSaveNoBaseline,
            TexSaveControlState::Blocked => MessageId::TexSaveBlocked,
            _ => return None,
        };
        Some(text_for(&self.locale_snapshot.get(), Message::new(id)))
    }

    pub(crate) fn tex_save_error_text(&self) -> Option<String> {
        let view = self.view.get();
        if let Some(active) = view.active_tex.as_ref()
            && active.reconciling
        {
            let id = if active.baseline_available {
                MessageId::TexSaveReplaceUnknown
            } else {
                MessageId::TexSaveUnknown
            };
            return Some(text_for(&self.locale_snapshot.get(), Message::new(id)));
        }
        if self.save_phase.get() != SavePhase::Result {
            return None;
        }
        self.save_error
            .get()
            .map(|id| text_for(&self.locale_snapshot.get(), Message::new(id)))
    }

    pub(crate) fn tex_save_status_text(&self) -> Option<String> {
        let view = self.view.get();
        if view
            .active_tex
            .as_ref()
            .is_some_and(|active| active.reconciling)
        {
            return None;
        }
        if self.save_phase.get() != SavePhase::Result {
            return None;
        }
        self.save_status
            .get()
            .map(|id| text_for(&self.locale_snapshot.get(), Message::new(id)))
    }

    pub(crate) fn finish_tex_save_result(&self, feedback: TexSaveFeedback) {
        self.save_phase.set(SavePhase::Result);
        if self.close_blocked.get_untracked() == Some(CloseBlocked::SaveInFlight) {
            self.close_blocked.set(None);
        }
        self.clear_save_feedback();
        self.save_context.with(|slot| *slot = None);
        self.tex_save_context.with(|slot| *slot = None);
        self.save_ticket.set(None);
        self.save_docs_ticket.with(|slot| *slot = None);
        self.bound_save_context.with(|slot| *slot = None);
        self.save_cancel.with(|slot| {
            let _ = slot.take();
        });
        let id = feedback.message();
        match feedback {
            TexSaveFeedback::Status(_) => self.save_status.set(Some(id)),
            TexSaveFeedback::Error(_) => self.save_error.set(Some(id)),
        }
    }
}
