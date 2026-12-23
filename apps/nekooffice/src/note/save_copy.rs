//! Create-only "save a copy" to a new file through the native Save dialog.
//!
//! The immutable copy bytes are captured at click time; editing the tab while
//! the dialog or worker is active does not recapture them. This flow never
//! touches the docs save binding, dirty state, revision, origin or Save button.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nekooffice_docs::ActiveView;
use nekooffice_platform::{
    CancelFlag, SelectedFilePort, SelectedFileTarget, SelectedFileWriteRequest,
};
use nsh_base::button;
use nsh_core::element::{blocking, pick_save_path};
use nsh_core::prelude::*;

use super::note_session_copy::{
    BUSY_TEXT, CopyContext, CopyFeedback, DIALOG_CANCELLED_TEXT, DIALOG_FAILED_TEXT,
    STATE_CHANGED_TEXT, TICKET_EXHAUSTED_TEXT, copy_state_changed, request_error_message,
    save_dialog, target_error_message,
};
use super::save_copy_prompt::{CopyResultGate, PromptCopyTarget, copy_result_gate};
use super::{CapturedCopy, IME_PENDING, NoteError, NoteUi, TEXT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveCopyPhase {
    Idle,
    DialogPending,
    WorkerRunning,
    Result,
}

pub(crate) const SAVE_COPY_LABEL: &str = "Save a copy to a new file…";
pub(crate) const SAVE_COPY_PENDING_TEXT: &str = "Waiting for a new file path…";
pub(crate) const SAVE_COPY_RUNNING_TEXT: &str = "Saving a copy…";
struct CopyWorkerLease(Arc<AtomicBool>);

impl CopyWorkerLease {
    fn acquire(shared: Arc<AtomicBool>) -> Option<Self> {
        shared
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| Self(shared))
    }
}

impl Drop for CopyWorkerLease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn save_copy_controls(note: NoteUi) -> impl IntoElement {
    when(
        move || !note.prompt_live(),
        move || active_save_copy_controls(note),
    )
}

fn active_save_copy_controls(note: NoteUi) -> impl IntoElement {
    let action = note;
    view()
        .flex_col()
        .gap(px(4.0))
        .child(
            view().flex_row().items_center().gap(px(8.0)).child(
                button()
                    .test_id("note-save-copy")
                    .disabled(move || note.save_copy_button_disabled())
                    .accessibility_label(SAVE_COPY_LABEL)
                    .on_press(move || action.begin_save_copy())
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(super::BORDER)
                    .bg(super::PANEL)
                    .child(text(SAVE_COPY_LABEL).text_size(px(12.0)).text_color(TEXT)),
            ),
        )
        .child(when(
            move || note.save_copy_phase.get() == SaveCopyPhase::DialogPending,
            move || {
                view().child(
                    text(SAVE_COPY_PENDING_TEXT)
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-save-copy-pending"),
                )
            },
        ))
        .child(when(
            move || note.save_copy_phase.get() == SaveCopyPhase::WorkerRunning,
            move || {
                view().child(
                    text(SAVE_COPY_RUNNING_TEXT)
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-save-copy-running"),
                )
            },
        ))
        .child(when(
            move || {
                note.save_copy_phase.get() == SaveCopyPhase::Result
                    && note.save_copy_status.get().is_some()
            },
            move || {
                view().child(
                    text(move || note.save_copy_status.get().unwrap_or_default())
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-save-copy-status"),
                )
            },
        ))
        .child(when(
            move || {
                note.save_copy_phase.get() == SaveCopyPhase::Result
                    && note.save_copy_error.get().is_some()
            },
            move || {
                view().child(
                    text(move || note.save_copy_error.get().unwrap_or_default())
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-save-copy-error"),
                )
            },
        ))
}

impl NoteUi {
    pub(crate) fn save_copy_pending(&self) -> bool {
        matches!(
            self.save_copy_phase.get(),
            SaveCopyPhase::DialogPending | SaveCopyPhase::WorkerRunning
        )
    }

    pub(crate) fn save_copy_pending_untracked(&self) -> bool {
        matches!(
            self.save_copy_phase.get_untracked(),
            SaveCopyPhase::DialogPending | SaveCopyPhase::WorkerRunning
        )
    }

    pub(crate) fn save_copy_button_disabled(&self) -> bool {
        self.prompt_live() || self.open_pending.get() || self.save_copy_pending()
    }

    pub(crate) fn save_copy_lease_busy(&self) -> bool {
        self.save_copy_lease
            .with(|lease| lease.load(Ordering::SeqCst))
    }

    pub(crate) fn clear_save_copy_feedback(&self) {
        self.save_copy_status.set(None);
        self.save_copy_error.set(None);
        self.save_copy_prompt_status.set(None);
        self.save_copy_prompt_error.set(None);
    }

    pub(crate) fn apply_copy_feedback(&self, context: CopyContext, feedback: CopyFeedback) {
        self.save_copy_phase.set(SaveCopyPhase::Result);
        self.clear_save_copy_feedback();
        match (context, feedback) {
            (CopyContext::Active(_), CopyFeedback::Status(message)) => {
                self.save_copy_status.set(Some(message.to_owned()));
            }
            (CopyContext::Active(_), CopyFeedback::Error(message)) => {
                self.save_copy_error.set(Some(message.to_owned()));
            }
            (CopyContext::ClosePrompt { .. }, CopyFeedback::Status(message)) => {
                self.save_copy_prompt_status.set(Some(message.to_owned()));
            }
            (CopyContext::ClosePrompt { .. }, CopyFeedback::Error(message)) => {
                self.save_copy_prompt_error.set(Some(message.to_owned()));
            }
        }
    }

    pub(crate) fn set_copy_status(&self, context: CopyContext, message: &'static str) {
        self.apply_copy_feedback(context, CopyFeedback::Status(message));
    }

    pub(crate) fn set_copy_error(&self, context: CopyContext, message: &'static str) {
        self.apply_copy_feedback(context, CopyFeedback::Error(message));
    }

    fn set_active_copy_error(&self, message: &'static str) {
        self.save_copy_phase.set(SaveCopyPhase::Result);
        self.clear_save_copy_feedback();
        self.save_copy_error.set(Some(message.to_owned()));
    }

    pub(crate) fn copy_context(&self) -> Option<CopyContext> {
        self.save_copy_context.with(|slot| *slot)
    }

    pub(crate) fn set_copy_context(&self, context: CopyContext) {
        self.save_copy_context.with(|slot| *slot = Some(context));
    }

    pub(crate) fn invalidate_save_copy(&self) {
        if let Some(cancel) = self.save_copy_cancel.with(|slot| slot.take()) {
            cancel.cancel();
        }
        self.save_copy_context.with(|slot| *slot = None);
        self.save_copy_ticket.set(None);
        self.save_copy_phase.set(SaveCopyPhase::Idle);
        self.clear_save_copy_feedback();
    }

    fn copy_target_current(&self, open: nekooffice_docs::OpenId) -> bool {
        let (active, tab_exists, input_pending) = self.session.with(|session| {
            let active = session.active();
            let tab_exists = session.view().tabs.iter().any(|tab| tab.open == open);
            let input_pending = session.can_begin_open().is_err();
            (active, tab_exists, input_pending)
        });
        !copy_state_changed(
            self.prompt_live_untracked(),
            self.panel_open.get_untracked(),
            active == ActiveView::Document(open) && tab_exists,
            input_pending,
        )
    }

    pub(crate) fn begin_save_copy(&self) {
        if self.prompt_live_untracked()
            || self.open_pending.get_untracked()
            || self.save_copy_pending_untracked()
        {
            return;
        }
        self.invalidate_rename();
        self.save_copy_phase.set(SaveCopyPhase::Idle);
        self.clear_save_copy_feedback();
        self.save_copy_ticket.set(None);
        self.save_copy_context.with(|slot| *slot = None);
        match self.session.with(|session| session.can_begin_open()) {
            Ok(()) => {}
            Err(NoteError::PromptActive) => return,
            Err(NoteError::InputPending(_)) => {
                self.set_active_copy_error(IME_PENDING);
                return;
            }
            Err(_) => return,
        }
        if self.save_copy_lease_busy() {
            self.set_active_copy_error(BUSY_TEXT);
            return;
        }
        let captured = match self.session.with(|session| session.capture_active_copy()) {
            Ok(captured) => captured,
            Err(_) => return,
        };
        self.set_copy_context(CopyContext::Active(captured.open));
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.set_active_copy_error(TICKET_EXHAUSTED_TEXT);
            return;
        };
        self.open_ticket.set(ticket);
        self.save_copy_ticket.set(Some(ticket));
        self.save_copy_cancel.with(|slot| *slot = None);
        self.save_copy_phase.set(SaveCopyPhase::DialogPending);
        self.clear_save_copy_feedback();
        let dialog = save_dialog(captured.kind);
        let answer = pick_save_path(dialog);
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = answer.await;
                note.finish_save_dialog(ticket, captured, result);
            });
        });
    }

    pub(crate) fn finish_save_dialog(
        &self,
        ticket: u64,
        captured: CapturedCopy,
        result: Result<Option<std::path::PathBuf>, String>,
    ) {
        if self.open_ticket.get_untracked() != ticket
            || self.save_copy_ticket.get_untracked() != Some(ticket)
            || self.save_copy_phase.get_untracked() != SaveCopyPhase::DialogPending
        {
            return;
        }
        let Some(context) = self.copy_context() else {
            return;
        };
        let gate = copy_result_gate(
            true,
            true,
            context,
            self.session.with(|session| session.current_prompt()),
        );
        match gate {
            CopyResultGate::Ignore => return,
            CopyResultGate::DropStale => {
                self.invalidate_save_copy();
                return;
            }
            CopyResultGate::Apply { .. } => {}
        }
        let context_open = match context {
            CopyContext::Active(open) | CopyContext::ClosePrompt { open, .. } => open,
        };
        if captured.open != context_open {
            self.invalidate_save_copy();
            return;
        }
        let path = match result {
            Ok(Some(path)) => path,
            Ok(None) => {
                self.set_copy_status(context, DIALOG_CANCELLED_TEXT);
                return;
            }
            Err(_) => {
                self.set_copy_error(context, DIALOG_FAILED_TEXT);
                return;
            }
        };
        let target = match SelectedFileTarget::new(path.into_os_string()) {
            Ok(target) => target,
            Err(error) => {
                self.set_copy_error(context, target_error_message(error));
                return;
            }
        };
        let CapturedCopy { bytes, .. } = captured;
        let request = match SelectedFileWriteRequest::new(target, bytes, ticket) {
            Ok(request) => request,
            Err(error) => {
                self.set_copy_error(context, request_error_message(error));
                return;
            }
        };
        match context {
            CopyContext::Active(open) => {
                if !self.copy_target_current(open) {
                    self.set_copy_error(context, STATE_CHANGED_TEXT);
                    return;
                }
            }
            CopyContext::ClosePrompt { token, open } => {
                match self
                    .session
                    .with(|session| session.prompt_copy_target_state(token, open))
                {
                    PromptCopyTarget::Stale => {
                        self.invalidate_save_copy();
                        return;
                    }
                    PromptCopyTarget::TabMissing { .. } => {
                        self.set_copy_error(context, STATE_CHANGED_TEXT);
                        return;
                    }
                    PromptCopyTarget::InputPending { .. } => {
                        self.set_copy_error(context, IME_PENDING);
                        return;
                    }
                    PromptCopyTarget::Current { .. } => {}
                }
            }
        }
        let Some(lease) = CopyWorkerLease::acquire(self.save_copy_lease.get()) else {
            self.set_copy_error(context, BUSY_TEXT);
            return;
        };
        let cancel = CancelFlag::new();
        self.save_copy_cancel
            .with(|slot| *slot = Some(cancel.clone()));
        self.clear_save_copy_feedback();
        self.save_copy_phase.set(SaveCopyPhase::WorkerRunning);
        let port: Arc<dyn SelectedFilePort> = self.selected_file.get();
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = port.write_new_file(&request, &cancel);
            (ticket, outcome)
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = match worker.await {
                    Ok((worker_ticket, outcome)) => Ok((worker_ticket, outcome)),
                    Err(_) => Err(()),
                };
                note.finish_save_copy_worker(ticket, result);
            });
        });
    }
}
