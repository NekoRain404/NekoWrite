//! Save button/feedback rendering and reactive disabled-reason guards.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use super::state::{BOUND_SAVE_LABEL, SaveDisabledReason, SaveFeedback, SavePhase};
use crate::note::{BORDER, CloseBlocked, NoteUi, PANEL, SAVE_AVAILABLE_LABEL, SAVE_LABEL, TEXT};
use crate::selector::text_for;
use crate::trash::copy::TrashMessage;

struct SaveReasonState {
    prompt: bool,
    open_pending: bool,
    copy_pending: bool,
    save_pending: bool,
    restore_pending: bool,
    lease_busy: bool,
    trash_pending: bool,
    reconciling: bool,
    input_pending: bool,
    target_bound: Option<bool>,
    baseline_available: bool,
    dirty: bool,
}

impl NoteUi {
    pub(crate) fn save_pending(&self) -> bool {
        matches!(
            self.save_phase.get(),
            SavePhase::DialogPending | SavePhase::WorkerRunning
        ) || self.tex_copy_pending()
            || self.writer_copy_pending()
    }

    pub(crate) fn save_pending_untracked(&self) -> bool {
        matches!(
            self.save_phase.get_untracked(),
            SavePhase::DialogPending | SavePhase::WorkerRunning
        ) || self.tex_copy_pending_untracked()
            || self.writer_copy_pending_untracked()
    }

    pub(crate) fn file_lease_busy(&self) -> bool {
        let _ = self.file_lease_epoch.get();
        super::super::note_file_lease::lease_busy(&self.file_lease.get())
    }

    pub(crate) fn file_lease_busy_untracked(&self) -> bool {
        let _ = self.file_lease_epoch.get_untracked();
        super::super::note_file_lease::lease_busy(&self.file_lease.get())
    }

    fn save_reason_with(
        &self,
        state: SaveReasonState,
        allow_trash: bool,
    ) -> Option<SaveDisabledReason> {
        if state.prompt {
            return Some(SaveDisabledReason::Prompt);
        }
        if state.open_pending {
            return Some(SaveDisabledReason::OpenPending);
        }
        if state.copy_pending {
            return Some(SaveDisabledReason::CopyPending);
        }
        if state.save_pending {
            return Some(SaveDisabledReason::SavePending);
        }
        if state.restore_pending {
            return Some(SaveDisabledReason::RestorePending);
        }
        if state.trash_pending && !allow_trash {
            return Some(SaveDisabledReason::Trash);
        }
        if state.lease_busy {
            return Some(SaveDisabledReason::LeaseBusy);
        }
        let bound = state.target_bound?;
        if state.reconciling {
            return Some(SaveDisabledReason::Reconciling);
        }
        if state.input_pending {
            return Some(SaveDisabledReason::InputPending);
        }
        if bound {
            if !state.dirty {
                return Some(SaveDisabledReason::BoundClean);
            }
            if !state.baseline_available {
                return Some(SaveDisabledReason::NoBaseline);
            }
            return None;
        }
        None
    }

    pub(crate) fn save_disabled_reason(&self) -> Option<SaveDisabledReason> {
        self.save_disabled_reason_inner(false, false)
    }

    pub(crate) fn save_disabled_reason_untracked(&self) -> Option<SaveDisabledReason> {
        self.save_disabled_reason_inner(true, false)
    }

    pub(crate) fn save_disabled_reason_for_trash_untracked(&self) -> Option<SaveDisabledReason> {
        self.save_disabled_reason_inner(true, true)
    }

    fn save_disabled_reason_inner(
        &self,
        untracked: bool,
        allow_trash: bool,
    ) -> Option<SaveDisabledReason> {
        let doc = if untracked {
            self.view.get_untracked().active_doc
        } else {
            self.view.get().active_doc
        };
        let (target_bound, reconciling, input_pending, baseline_available, dirty) =
            match doc.as_ref() {
                Some(doc) => (
                    Some(doc.target_bound),
                    doc.reconciling,
                    doc.input_pending,
                    doc.baseline_available,
                    doc.dirty,
                ),
                None => (None, false, false, false, false),
            };
        let trash_pending = if untracked {
            self.trash_reservation_active()
        } else {
            !self.trash_reservations.get().is_empty()
        };
        let state = if untracked {
            SaveReasonState {
                prompt: self.prompt_live_untracked(),
                open_pending: self.open_pending.get_untracked(),
                copy_pending: self.save_copy_pending_untracked()
                    || self.tex_copy_pending_untracked()
                    || self.writer_copy_pending_untracked(),
                save_pending: self.save_pending_untracked(),
                restore_pending: self.history_restore_pending.get_untracked(),
                lease_busy: self.file_lease_busy_untracked(),
                trash_pending,
                reconciling,
                input_pending,
                target_bound,
                baseline_available,
                dirty,
            }
        } else {
            SaveReasonState {
                prompt: self.prompt_live(),
                open_pending: self.open_pending.get(),
                copy_pending: self.save_copy_pending()
                    || self.tex_copy_pending()
                    || self.writer_copy_pending(),
                save_pending: self.save_pending(),
                restore_pending: self.history_restore_pending.get(),
                lease_busy: self.file_lease_busy(),
                trash_pending,
                reconciling,
                input_pending,
                target_bound,
                baseline_available,
                dirty,
            }
        };
        self.save_reason_with(state, allow_trash)
    }

    pub(crate) fn save_disabled_reason_text(&self) -> Option<String> {
        let snapshot = self.locale_snapshot.get();
        let reason = self.save_disabled_reason()?;
        if reason == SaveDisabledReason::Trash {
            Some(TrashMessage::plain(MessageId::TrashBusy).render(&snapshot))
        } else {
            Some(text_for(&snapshot, Message::new(reason.message())))
        }
    }

    pub(crate) fn save_disabled(&self) -> bool {
        self.view.get().active_doc.is_none() || self.save_disabled_reason().is_some()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn save_disabled_untracked(&self) -> bool {
        self.view.get_untracked().active_doc.is_none()
            || self.save_disabled_reason_untracked().is_some()
    }

    pub(crate) fn save_button_label(&self) -> MessageId {
        if self.save_disabled() {
            SAVE_LABEL
        } else if self
            .view
            .get()
            .active_doc
            .as_ref()
            .is_some_and(|doc| doc.target_bound)
        {
            BOUND_SAVE_LABEL
        } else {
            SAVE_AVAILABLE_LABEL
        }
    }

    pub(crate) fn clear_save_feedback(&self) {
        self.save_status.set(None);
        self.save_error.set(None);
        self.save_history_warning.set(None);
    }

    /// Clear only an already-finished Save result; never touches an in-flight
    /// dialog/worker or its context.
    pub(crate) fn clear_save_result(&self) {
        if self.save_pending_untracked() {
            return;
        }
        self.save_phase.set(SavePhase::Idle);
        self.clear_save_feedback();
        self.save_context.with(|slot| *slot = None);
        self.tex_save_context.with(|slot| *slot = None);
        self.save_ticket.set(None);
        self.save_docs_ticket.with(|slot| *slot = None);
        self.bound_save_context.with(|slot| *slot = None);
        self.save_cancel.with(|slot| {
            let _ = slot.take();
        });
        self.clear_tex_copy_result();
        self.clear_writer_copy_result();
    }

    pub(crate) fn finish_save_result(&self, feedback: SaveFeedback) {
        self.save_phase.set(SavePhase::Result);
        self.clear_writer_copy_result();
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
        match feedback {
            SaveFeedback::Status(message) => self.save_status.set(Some(message)),
            SaveFeedback::Error(message) => self.save_error.set(Some(message)),
        }
    }
}

pub(crate) fn save_controls(note: NoteUi) -> impl IntoElement {
    let action = note;
    view()
        .flex_col()
        .gap(px(4.0))
        .min_w(px(0.0))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .min_w(px(0.0))
                .child(
                    button()
                        .test_id("note-save")
                        .disabled(move || note.save_disabled())
                        .accessibility_label(move || {
                            Some(SharedString::from(text_for(
                                &note.locale_snapshot.get(),
                                Message::new(note.save_button_label()),
                            )))
                        })
                        .on_press(move || action.begin_save())
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(BORDER)
                        .bg(PANEL)
                        .child(
                            text(move || {
                                text_for(
                                    &note.locale_snapshot.get(),
                                    Message::new(note.save_button_label()),
                                )
                            })
                            .text_size(px(12.0))
                            .text_color(TEXT),
                        ),
                )
                .child(super::super::note_save_history_view::save_history_button(
                    note,
                ))
                .child(when(
                    move || note.save_disabled_reason_text().is_some(),
                    move || {
                        text(move || note.save_disabled_reason_text().unwrap_or_default())
                            .flex_1()
                            .basis(px(160.0))
                            .min_w(px(0.0))
                            .whitespace_normal()
                            .text_size(px(11.0))
                            .text_color(TEXT)
                            .test_id("note-save-reason")
                    },
                )),
        )
        .child(when(
            move || note.save_phase.get() == SavePhase::DialogPending,
            move || {
                view().child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::NoteSavePending),
                        )
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-pending"),
                )
            },
        ))
        .child(when(
            move || note.save_phase.get() == SavePhase::WorkerRunning,
            move || {
                view().child(
                    text(move || {
                        text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::NoteSaveRunning),
                        )
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-running"),
                )
            },
        ))
        .child(when(
            move || note.save_phase.get() == SavePhase::Result && note.save_status.get().is_some(),
            move || {
                view().child(
                    text(move || {
                        note.save_status
                            .get()
                            .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                            .unwrap_or_default()
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-status"),
                )
            },
        ))
        .child(when(
            move || note.save_phase.get() == SavePhase::Result && note.save_error.get().is_some(),
            move || {
                view().child(
                    text(move || {
                        note.save_error
                            .get()
                            .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                            .unwrap_or_default()
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-save-error"),
                )
            },
        ))
}
