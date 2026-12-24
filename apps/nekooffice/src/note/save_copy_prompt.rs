//! Prompt-owned save-copy context, predicates, feedback UI and start flow.
//!
//! The copy captured from a close prompt targets the prompt's tab (which may
//! not be active), writes immutable bytes through the shared create-only
//! worker, and never advances or discards the prompt on success.

use nekooffice_docs::{OpenId, PromptToken};
use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::element::pick_save_path;
use nsh_core::prelude::*;

use super::note_session::NoteSession;
use super::note_session_copy::{
    BUSY_TEXT, CopyContext, CopyFeedback, TICKET_EXHAUSTED_TEXT, WORKER_PANIC_TEXT,
    copy_feedback_for, save_dialog,
};
use super::save_copy::SaveCopyPhase;
use super::{IME_PENDING, NoteUi};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PromptCopyTarget {
    Stale,
    TabMissing { window: bool },
    InputPending { window: bool },
    Current { window: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyResultGate {
    Ignore,
    DropStale,
    Apply { window: Option<bool> },
}

pub(crate) fn prompt_matches(
    current: Option<(PromptToken, OpenId, bool)>,
    token: PromptToken,
    open: OpenId,
) -> Option<bool> {
    current.and_then(|(current_token, current_open, window)| {
        (current_token == token && current_open == open).then_some(window)
    })
}

pub(crate) fn prompt_copy_target(
    current: Option<(PromptToken, OpenId, bool)>,
    tab: Option<bool>,
    token: PromptToken,
    open: OpenId,
) -> PromptCopyTarget {
    let Some(window) = prompt_matches(current, token, open) else {
        return PromptCopyTarget::Stale;
    };
    match tab {
        None => PromptCopyTarget::TabMissing { window },
        Some(true) => PromptCopyTarget::InputPending { window },
        Some(false) => PromptCopyTarget::Current { window },
    }
}

pub(crate) fn copy_result_gate(
    ticket_matches: bool,
    phase_matches: bool,
    context: CopyContext,
    current_prompt: Option<(PromptToken, OpenId, bool)>,
) -> CopyResultGate {
    if !ticket_matches || !phase_matches {
        return CopyResultGate::Ignore;
    }
    match context {
        CopyContext::Active(_) => CopyResultGate::Apply { window: None },
        CopyContext::ClosePrompt { token, open } => {
            match prompt_matches(current_prompt, token, open) {
                Some(window) => CopyResultGate::Apply {
                    window: Some(window),
                },
                None => CopyResultGate::DropStale,
            }
        }
    }
}

pub(crate) fn worker_feedback(
    context: CopyContext,
    prompt_window: bool,
    result: Result<SelectedFileWriteOutcome, ()>,
) -> CopyFeedback {
    match result {
        Ok(outcome) => copy_feedback_for(context, prompt_window, outcome),
        Err(()) => CopyFeedback::Error(WORKER_PANIC_TEXT),
    }
}

impl NoteSession {
    pub(super) fn current_prompt(&self) -> Option<(PromptToken, OpenId, bool)> {
        self.prompt
            .as_ref()
            .map(|state| (state.prompt.token, state.prompt.target, state.window))
    }

    pub(super) fn prompt_copy_target_state(
        &self,
        token: PromptToken,
        open: OpenId,
    ) -> PromptCopyTarget {
        let tab = self.workspace.snapshot(open).and_then(|snapshot| {
            self.tabs
                .contains_key(&open)
                .then_some(snapshot.input_pending)
        });
        prompt_copy_target(self.current_prompt(), tab, token, open)
    }
}

impl NoteUi {
    pub(crate) fn prompt_copy_buttons_disabled(&self) -> bool {
        self.save_copy_pending() || self.save_pending()
    }

    fn prompt_copy_context_matches(&self, token: PromptToken, open: OpenId) -> bool {
        self.save_copy_context.with(|slot| {
            matches!(
                *slot,
                Some(CopyContext::ClosePrompt {
                    token: current_token,
                    open: current_open,
                }) if current_token == token && current_open == open
            )
        })
    }

    pub(crate) fn prompt_copy_phase(
        &self,
        token: PromptToken,
        open: OpenId,
    ) -> Option<SaveCopyPhase> {
        let phase = self.save_copy_phase.get();
        self.prompt_copy_context_matches(token, open)
            .then_some(phase)
    }

    pub(crate) fn begin_close_prompt_save_copy(&self, token: PromptToken, open: OpenId) {
        if self.save_copy_pending_untracked() || self.trash_reservation_active() {
            return;
        }
        let context = CopyContext::ClosePrompt { token, open };
        match self
            .session
            .with(|session| session.prompt_copy_target_state(token, open))
        {
            PromptCopyTarget::Stale | PromptCopyTarget::TabMissing { .. } => {
                if self.copy_context() == Some(context) {
                    self.invalidate_save_copy();
                }
                return;
            }
            PromptCopyTarget::InputPending { .. } => {
                self.save_copy_ticket.set(None);
                self.set_copy_context(context);
                self.set_copy_error(context, IME_PENDING);
                return;
            }
            PromptCopyTarget::Current { .. } => {}
        }
        self.save_copy_ticket.set(None);
        self.set_copy_context(context);
        self.clear_save_copy_feedback();
        if self.open_pending.get_untracked() || self.save_copy_lease_busy_untracked() {
            self.set_copy_error(context, BUSY_TEXT);
            return;
        }
        let captured = match self.session.with(|session| session.capture_copy(open)) {
            Ok(captured) if captured.open == open => captured,
            _ => {
                self.invalidate_save_copy();
                return;
            }
        };
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.set_copy_error(context, TICKET_EXHAUSTED_TEXT);
            return;
        };
        self.open_ticket.set(ticket);
        self.save_copy_ticket.set(Some(ticket));
        self.save_copy_cancel.with(|slot| *slot = None);
        self.clear_save_copy_feedback();
        self.save_copy_phase.set(SaveCopyPhase::DialogPending);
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

    pub(crate) fn finish_save_copy_worker(
        &self,
        ticket: u64,
        result: Result<(u64, SelectedFileWriteOutcome), ()>,
    ) {
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        // The worker has already attempted the create-only write, so report the
        // real outcome to the prompt that started it. Prompt switches clear the
        // phase and ticket first, so stale results are dropped above; target
        // state changes (such as a later IME composition) must not rewrite a
        // published outcome.
        if self.open_ticket.get_untracked() != ticket
            || self.save_copy_ticket.get_untracked() != Some(ticket)
            || self.save_copy_phase.get_untracked() != SaveCopyPhase::WorkerRunning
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
        let prompt_window = match gate {
            CopyResultGate::Ignore => return,
            CopyResultGate::DropStale => {
                self.invalidate_save_copy();
                return;
            }
            CopyResultGate::Apply { window } => window.unwrap_or(false),
        };
        self.save_copy_cancel.with(|slot| {
            let _ = slot.take();
        });
        let feedback = match result {
            Ok((worker_ticket, outcome)) if worker_ticket == ticket => {
                worker_feedback(context, prompt_window, Ok(outcome))
            }
            _ => worker_feedback(context, prompt_window, Err(())),
        };
        self.apply_copy_feedback(context, feedback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::note_session_copy::{
        PROMPT_SINGLE_SUCCESS_TEXT, PROMPT_WINDOW_SUCCESS_TEXT, TARGET_EXISTS_TEXT,
    };
    use crate::note::{NoteKind, NoteSeed};
    use nekooffice_docs::{CloseDecision, CloseProgress};

    fn prompt_token(progress: CloseProgress) -> PromptToken {
        match progress {
            CloseProgress::Prompt(prompt) => prompt.token,
            other => panic!("unexpected close progress: {other:?}"),
        }
    }

    fn dirty_prompt() -> (PromptToken, PromptToken, OpenId) {
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_note(NoteKind::Md).expect("md");
        let generation = session.mount_editor(open).expect("mount");
        session
            .edit_from_editor(open, generation, None, "dirty")
            .expect("edit");
        let first = prompt_token(session.begin_close_tab(open).expect("close"));
        session
            .answer_prompt(first, CloseDecision::Cancel)
            .expect("cancel");
        let second = prompt_token(session.begin_close_tab(open).expect("close again"));
        (first, second, open)
    }

    #[test]
    fn prompt_predicate_tracks_current_token_target_and_tab_state() {
        let (first, second, open) = dirty_prompt();
        assert_ne!(first, second);
        assert_eq!(prompt_matches(None, first, open), None);
        assert_eq!(
            prompt_copy_target(Some((second, open, false)), None, first, open),
            PromptCopyTarget::Stale
        );
        assert_eq!(
            prompt_copy_target(Some((second, open, true)), Some(false), second, open),
            PromptCopyTarget::Current { window: true }
        );
        assert_eq!(
            prompt_copy_target(Some((second, open, false)), Some(true), second, open),
            PromptCopyTarget::InputPending { window: false }
        );
        assert_eq!(
            prompt_copy_target(Some((second, open, false)), None, second, open),
            PromptCopyTarget::TabMissing { window: false }
        );
    }

    #[test]
    fn stale_prompt_drops_late_success_failure_and_panic_before_mapping() {
        let (old_token, new_token, open) = dirty_prompt();
        let old_context = CopyContext::ClosePrompt {
            token: old_token,
            open,
        };
        let new_prompt = Some((new_token, open, false));
        for (ticket_matches, phase_matches) in [(true, false), (false, true), (false, false)] {
            assert_eq!(
                copy_result_gate(ticket_matches, phase_matches, old_context, new_prompt),
                CopyResultGate::Ignore
            );
        }
        for outcome in [
            Ok(SelectedFileWriteOutcome::Created),
            Ok(SelectedFileWriteOutcome::TargetExists),
            Ok(SelectedFileWriteOutcome::Failed),
            Ok(SelectedFileWriteOutcome::Unconfirmed),
            Err(()),
        ] {
            // Stale identity drops before any outcome mapping or feedback write.
            assert_eq!(
                copy_result_gate(true, true, old_context, new_prompt),
                CopyResultGate::DropStale
            );
            let _ = worker_feedback(old_context, false, outcome);
        }
        assert_eq!(
            copy_result_gate(true, true, old_context, Some((old_token, open, false))),
            CopyResultGate::Apply {
                window: Some(false)
            }
        );
        assert_eq!(
            copy_result_gate(true, true, old_context, Some((old_token, open, true))),
            CopyResultGate::Apply { window: Some(true) }
        );
        assert_eq!(
            copy_result_gate(true, true, CopyContext::Active(open), new_prompt),
            CopyResultGate::Apply { window: None }
        );
    }

    #[test]
    fn worker_feedback_keeps_context_success_and_panic_copy() {
        let (token, _, open) = dirty_prompt();
        let prompt = CopyContext::ClosePrompt { token, open };
        assert_eq!(
            worker_feedback(prompt, false, Ok(SelectedFileWriteOutcome::Created)),
            CopyFeedback::Status(PROMPT_SINGLE_SUCCESS_TEXT)
        );
        assert_eq!(
            worker_feedback(prompt, true, Ok(SelectedFileWriteOutcome::Created)),
            CopyFeedback::Status(PROMPT_WINDOW_SUCCESS_TEXT)
        );
        assert_eq!(
            worker_feedback(prompt, false, Ok(SelectedFileWriteOutcome::TargetExists)),
            CopyFeedback::Error(TARGET_EXISTS_TEXT)
        );
        assert_eq!(
            worker_feedback(prompt, false, Err(())),
            CopyFeedback::Error(WORKER_PANIC_TEXT)
        );
    }
}
