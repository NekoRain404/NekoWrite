//! Create-only "save a copy" to a new file through the native Save dialog.
//!
//! The immutable copy bytes are captured at click time; editing the tab while
//! the dialog or worker is active does not recapture them. This flow never
//! touches the docs save binding, dirty state, revision, origin or Save button.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nekooffice_docs::ActiveView;
use nekooffice_platform::{
    CancelFlag, SelectedFilePort, SelectedFileTarget, SelectedFileWriteOutcome,
    SelectedFileWriteRequest,
};
use nsh_base::button;
use nsh_core::element::{blocking, pick_save_path};
use nsh_core::prelude::*;

use super::note_session_copy::{
    BUSY_TEXT, CopyFeedback, DIALOG_CANCELLED_TEXT, DIALOG_FAILED_TEXT, STATE_CHANGED_TEXT,
    TICKET_EXHAUSTED_TEXT, WORKER_PANIC_TEXT, copy_state_changed, outcome_feedback,
    request_error_message, save_dialog, target_error_message,
};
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

    fn save_copy_lease_busy(&self) -> bool {
        self.save_copy_lease
            .with(|lease| lease.load(Ordering::SeqCst))
    }

    fn clear_save_copy_feedback(&self) {
        self.save_copy_status.set(None);
        self.save_copy_error.set(None);
    }

    fn set_save_copy_status(&self, message: &'static str) {
        self.save_copy_phase.set(SaveCopyPhase::Result);
        self.save_copy_status.set(Some(message.to_owned()));
        self.save_copy_error.set(None);
    }

    fn set_save_copy_error(&self, message: &'static str) {
        self.save_copy_phase.set(SaveCopyPhase::Result);
        self.save_copy_status.set(None);
        self.save_copy_error.set(Some(message.to_owned()));
    }

    pub(crate) fn invalidate_save_copy(&self) {
        if let Some(cancel) = self.save_copy_cancel.with(|slot| slot.take()) {
            cancel.cancel();
        }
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
        self.save_copy_phase.set(SaveCopyPhase::Idle);
        self.clear_save_copy_feedback();
        match self.session.with(|session| session.can_begin_open()) {
            Ok(()) => {}
            Err(NoteError::PromptActive) => return,
            Err(NoteError::InputPending(_)) => {
                self.set_save_copy_error(IME_PENDING);
                return;
            }
            Err(_) => return,
        }
        if self.save_copy_lease_busy() {
            self.set_save_copy_error(BUSY_TEXT);
            return;
        }
        let captured = match self.session.with(|session| session.capture_active_copy()) {
            Ok(captured) => captured,
            Err(_) => return,
        };
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.set_save_copy_error(TICKET_EXHAUSTED_TEXT);
            return;
        };
        self.open_ticket.set(ticket);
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

    fn finish_save_dialog(
        &self,
        ticket: u64,
        captured: CapturedCopy,
        result: Result<Option<std::path::PathBuf>, String>,
    ) {
        if self.open_ticket.get_untracked() != ticket
            || self.save_copy_phase.get_untracked() != SaveCopyPhase::DialogPending
        {
            return;
        }
        let path = match result {
            Ok(Some(path)) => path,
            Ok(None) => {
                self.set_save_copy_status(DIALOG_CANCELLED_TEXT);
                return;
            }
            Err(_) => {
                self.set_save_copy_error(DIALOG_FAILED_TEXT);
                return;
            }
        };
        let target = match SelectedFileTarget::new(path.into_os_string()) {
            Ok(target) => target,
            Err(error) => {
                self.set_save_copy_error(target_error_message(error));
                return;
            }
        };
        let CapturedCopy { open, bytes, .. } = captured;
        let request = match SelectedFileWriteRequest::new(target, bytes, ticket) {
            Ok(request) => request,
            Err(error) => {
                self.set_save_copy_error(request_error_message(error));
                return;
            }
        };
        if !self.copy_target_current(open) {
            self.set_save_copy_error(STATE_CHANGED_TEXT);
            return;
        }
        let Some(lease) = CopyWorkerLease::acquire(self.save_copy_lease.get()) else {
            self.set_save_copy_error(BUSY_TEXT);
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

    fn finish_save_copy_worker(
        &self,
        ticket: u64,
        result: Result<(u64, SelectedFileWriteOutcome), ()>,
    ) {
        // The worker has already attempted the create-only write, so report the
        // real outcome. Pre-publish state checks live in finish_save_dialog;
        // prompt/panel/tab/navigation/window invalidation clears the phase and
        // ticket first, so those late results are dropped above.
        if self.open_ticket.get_untracked() != ticket
            || self.save_copy_phase.get_untracked() != SaveCopyPhase::WorkerRunning
        {
            return;
        }
        self.save_copy_cancel.with(|slot| {
            let _ = slot.take();
        });
        match result {
            Ok((worker_ticket, outcome)) if worker_ticket == ticket => {
                match outcome_feedback(outcome) {
                    CopyFeedback::Status(message) => self.set_save_copy_status(message),
                    CopyFeedback::Error(message) => self.set_save_copy_error(message),
                }
            }
            _ => self.set_save_copy_error(WORKER_PANIC_TEXT),
        }
    }
}
