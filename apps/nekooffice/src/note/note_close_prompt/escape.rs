//! Escape handling for unsaved-close prompts. The key only cancels the
//! current close round; it never saves, discards or closes a window.

use nekooffice_docs::{CloseDecision, PromptToken};

use super::super::NoteUi;

/// Returns whether a live prompt consumed this Escape. A higher owner keeps
/// the key but still consumes it so history or Settings cannot run underneath.
pub(crate) fn handle_escape(note: NoteUi) -> bool {
    if note
        .session
        .with(|session| session.current_prompt())
        .is_none()
    {
        return false;
    }
    if note.escape_higher_owner_active() {
        return true;
    }
    // Capture the token and window from the session's current prompt, never
    // from a UI snapshot that could outlive a replaced round.
    let Some((token, _open, window)) = note.session.with(|session| session.current_prompt()) else {
        return true;
    };
    cancel_prompt_for_escape(note, token, window);
    true
}

/// Shared by Escape and tests that inject an old token. A stale answer stays
/// silent: it must not mark close_stale or disturb a newer prompt.
pub(crate) fn cancel_prompt_for_escape(note: NoteUi, token: PromptToken, window: bool) {
    note.answer_prompt_effect(token, CloseDecision::Cancel, window, None, false);
}
