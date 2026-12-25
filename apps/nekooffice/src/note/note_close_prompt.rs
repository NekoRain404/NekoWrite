//! Modal close prompt rendering and close-progress feedback for memory notes.

mod copy;
mod escape;
#[cfg(test)]
mod escape_tests;

use nekooffice_docs::{
    ActiveView, CloseAnswer, CloseBlock, CloseDecision, CloseProgress, OpenId, PromptToken,
};
use nekooffice_localization::MessageId;
use nsh_core::{element::desktop::WindowRef, prelude::*};

use super::note_session::{NoteSession, PromptState};
use super::save_copy::{SAVE_COPY_PENDING_TEXT, SAVE_COPY_RUNNING_TEXT, SaveCopyPhase};
use super::{NoteError, NoteUi, PromptView};
use crate::note::{
    BLOCKED_CHANGED, BLOCKED_WINDOW_RECHECK, BORDER, CLOSE_CANCELLED, CLOSE_SAVE_BOUND_REASON,
    CLOSE_SAVE_PENDING, CLOSE_SAVE_RECONCILING, CLOSE_SAVE_TARGETLESS_REASON, IME_PENDING, PANEL,
    TAB_CLOSED, TEXT,
};

use copy::PromptChoice;

pub(crate) fn handle_progress(
    note: NoteUi,
    progress: CloseProgress,
    window: bool,
    win: Option<&WindowRef>,
    active_before: ActiveView,
) {
    note.invalidate_rename();
    note.invalidate_save_copy();
    match progress {
        CloseProgress::Prompt(_) => {
            note.close_stale.set(false);
            note.close_blocked.set(None);
            note.edit_error.set(false);
            note.sync();
        }
        CloseProgress::Done(_) => {
            // Closing a background tab leaves the active tab's Save feedback
            // in place; only a close that changes the active document clears it.
            let active_after = note.session.with(|session| session.active());
            if active_after != active_before {
                note.clear_save_result();
            }
            note.close_stale.set(false);
            note.close_blocked.set(None);
            note.edit_error.set(false);
            note.sync();
            if window {
                if let Some(win) = win {
                    win.close();
                }
            } else {
                note.status.set(Some(TAB_CLOSED.to_owned()));
            }
        }
        CloseProgress::Cancelled(_) => {
            note.close_stale.set(false);
            note.close_blocked.set(None);
            note.sync();
            note.status.set(Some(CLOSE_CANCELLED.to_owned()));
        }
        CloseProgress::Blocked(block, _) => {
            note.close_stale.set(false);
            let message = NoteUi::close_blocked_text(&block);
            note.close_blocked.set(Some(message));
            note.sync();
            if matches!(block, CloseBlock::InputPending(_)) {
                note.status.set(Some(IME_PENDING.to_owned()));
            }
        }
        CloseProgress::Saving(_, open) => {
            let target_bound = note
                .session
                .with(|session| session.prompt_target_bound(open));
            let reason = if target_bound {
                CLOSE_SAVE_BOUND_REASON
            } else {
                CLOSE_SAVE_TARGETLESS_REASON
            };
            note.sync();
            note.status.set(Some(reason.to_owned()));
        }
    }
}

pub(crate) fn handle_escape(note: NoteUi) -> bool {
    escape::handle_escape(note)
}

pub(crate) fn close_prompt_panel(note: NoteUi, win: WindowRef) -> impl IntoElement {
    each(
        move || note.view.get().prompt.into_iter().collect::<Vec<_>>(),
        |prompt: &PromptView| prompt.token,
        move |prompt, _| prompt_box(prompt, note, win.clone()),
    )
}

fn prompt_box(prompt: ReadSignal<PromptView>, note: NoteUi, win: WindowRef) -> impl IntoElement {
    let captured = prompt.get_untracked();
    let token = captured.token;
    let open = captured.target;
    let window = captured.window;
    let close_save_reason = if captured.target_bound {
        CLOSE_SAVE_BOUND_REASON
    } else {
        CLOSE_SAVE_TARGETLESS_REASON
    };
    let snapshot = note.locale_snapshot;
    let title_copy = copy::PromptTitle {
        window,
        display: captured.display,
        title: captured.title,
    };
    let title_label = title_copy.clone();
    let title_text = title_copy.clone();
    let save_copy_title = title_copy.clone();
    let discard_title = title_copy.clone();
    let discard_decision = PromptChoice::Discard
        .decision()
        .expect("discard maps to a close decision");
    let cancel_decision = PromptChoice::Cancel
        .decision()
        .expect("cancel maps to a close decision");
    let discard_win = win.clone();
    let cancel_win = win;
    view()
        .test_id("note-close-prompt")
        .label(move || SharedString::from(copy::title_text(&snapshot.get(), &title_label)))
        .flex_col()
        .gap(px(6.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || copy::title_text(&snapshot.get(), &title_text))
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("note-close-prompt-title"),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(copy::prompt_button(
                    note,
                    "note-close-save",
                    MessageId::NoteCloseSaveDisabled,
                    || true,
                    || {},
                ))
                .child(copy::prompt_button(
                    note,
                    "note-close-save-copy",
                    MessageId::NoteCloseSaveCopy,
                    move || {
                        let ready = copy::title_available(&snapshot.get(), &save_copy_title);
                        !PromptChoice::SaveCopy.enabled(ready, note.prompt_copy_buttons_disabled())
                    },
                    move || note.begin_close_prompt_save_copy(token, open),
                ))
                .child(copy::prompt_button(
                    note,
                    "note-close-discard",
                    MessageId::NoteCloseDiscard,
                    move || {
                        let ready = copy::title_available(&snapshot.get(), &discard_title);
                        !PromptChoice::Discard.enabled(ready, note.prompt_copy_buttons_disabled())
                    },
                    move || {
                        note.answer_prompt(token, discard_decision, window, &discard_win);
                    },
                ))
                .child(copy::prompt_button(
                    note,
                    "note-close-cancel",
                    MessageId::NoteCloseCancel,
                    move || {
                        !PromptChoice::Cancel.enabled(true, note.prompt_copy_buttons_disabled())
                    },
                    move || {
                        note.answer_prompt(token, cancel_decision, window, &cancel_win);
                    },
                )),
        )
        .child(
            text(close_save_reason)
                .text_size(px(11.0))
                .text_color(TEXT)
                .test_id("note-close-save-reason"),
        )
        .child(prompt_copy_feedback(note, token, open))
}

fn prompt_copy_line(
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

fn prompt_copy_feedback(note: NoteUi, token: PromptToken, open: OpenId) -> impl IntoElement {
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

impl NoteSession {
    pub fn begin_close_tab(
        &mut self,
        open: nekooffice_docs::OpenId,
    ) -> Result<CloseProgress, NoteError> {
        if self.prompt.is_some() {
            return Err(NoteError::PromptActive);
        }
        let progress = self.workspace.begin_close(open);
        Ok(self.apply_progress(progress, false, None))
    }

    pub fn begin_close_window(&mut self) -> Result<CloseProgress, NoteError> {
        if self.prompt.is_some() {
            return Err(NoteError::PromptActive);
        }
        let progress = self.workspace.begin_close_window();
        Ok(self.apply_progress(progress, true, None))
    }

    pub fn answer_prompt(
        &mut self,
        token: PromptToken,
        decision: CloseDecision,
    ) -> Result<CloseProgress, NoteError> {
        let window = self.prompt.as_ref().is_some_and(|state| state.window);
        match self.workspace.answer_close(token, decision) {
            CloseAnswer::StaleAnswer => Err(NoteError::StaleAnswer),
            CloseAnswer::Progress(progress) => {
                Ok(self.apply_progress(progress, window, Some(decision)))
            }
        }
    }

    fn apply_progress(
        &mut self,
        progress: CloseProgress,
        window: bool,
        decision: Option<CloseDecision>,
    ) -> CloseProgress {
        match &progress {
            CloseProgress::Prompt(prompt) => {
                self.prompt = Some(PromptState {
                    prompt: prompt.clone(),
                    window,
                });
            }
            CloseProgress::Done(closed) => {
                self.prompt = None;
                for open in closed {
                    self.tabs.remove(open);
                }
                if window {
                    self.clear_disk_mappings();
                } else {
                    self.remove_closed_disk_tabs(closed);
                }
            }
            CloseProgress::Cancelled(_) => {
                self.prompt = None;
            }
            CloseProgress::Blocked(_, _) => {
                // A Save answer keeps the docs prompt alive; every other
                // blocked answer/round ends the prompt while keeping tabs.
                if decision != Some(CloseDecision::Save) {
                    self.prompt = None;
                }
            }
            CloseProgress::Saving(_, _) => {
                self.prompt = None;
            }
        }
        progress
    }
}

pub(crate) fn answer_prompt_allowed(copy_pending: bool, save_pending: bool) -> bool {
    !copy_pending && !save_pending
}

impl NoteUi {
    pub(crate) fn close_blocked_text(block: &CloseBlock) -> String {
        match block {
            CloseBlock::Changed(_) => BLOCKED_CHANGED.to_owned(),
            CloseBlock::WindowRecheckFailed => BLOCKED_WINDOW_RECHECK.to_owned(),
            CloseBlock::InputPending(_) => IME_PENDING.to_owned(),
            CloseBlock::NoSaveTarget(_) => CLOSE_SAVE_TARGETLESS_REASON.to_owned(),
            CloseBlock::SaveInFlight(_) => CLOSE_SAVE_PENDING.to_owned(),
            CloseBlock::ReconcileLocked(_) => CLOSE_SAVE_RECONCILING.to_owned(),
            _ => "Close cannot complete: nothing was discarded.".to_owned(),
        }
    }

    fn answer_prompt_if_allowed(
        &self,
        token: PromptToken,
        decision: CloseDecision,
    ) -> Option<Result<CloseProgress, NoteError>> {
        if !answer_prompt_allowed(
            self.save_copy_pending_untracked(),
            self.save_pending_untracked(),
        ) {
            return None;
        }
        Some(
            self.session
                .with(|session| session.answer_prompt(token, decision)),
        )
    }

    /// Shared Cancel/answer path. Escape injects no WindowRef because its only
    /// decision is Cancel, which never closes the window; stale button answers
    /// keep their existing feedback while Escape stale answers stay silent.
    pub(crate) fn answer_prompt_effect(
        &self,
        token: PromptToken,
        decision: CloseDecision,
        window: bool,
        win: Option<&WindowRef>,
        stale_feedback: bool,
    ) {
        let active_before = self.session.with(|session| session.active());
        let Some(result) = self.answer_prompt_if_allowed(token, decision) else {
            return;
        };
        match result {
            Ok(progress) => handle_progress(*self, progress, window, win, active_before),
            Err(NoteError::StaleAnswer) => {
                if stale_feedback {
                    self.close_stale.set(true);
                }
            }
            Err(_) => {}
        }
    }

    pub(crate) fn answer_prompt(
        &self,
        token: PromptToken,
        decision: CloseDecision,
        window: bool,
        win: &WindowRef,
    ) {
        self.answer_prompt_effect(token, decision, window, Some(win), true);
    }
}

#[cfg(test)]
mod tests {
    use super::answer_prompt_allowed;

    #[test]
    fn direct_answer_is_ignored_while_prompt_copy_or_save_is_pending() {
        assert!(!answer_prompt_allowed(true, false));
        assert!(!answer_prompt_allowed(false, true));
        assert!(!answer_prompt_allowed(true, true));
        assert!(answer_prompt_allowed(false, false));
    }
}
