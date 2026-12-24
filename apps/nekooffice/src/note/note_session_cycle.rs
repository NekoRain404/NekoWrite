//! Pure session wrapper for window-level tab cycling.

use nekooffice_docs::{OpenId, Refusal};

use super::NoteError;
use super::note_session::NoteSession;

impl NoteSession {
    /// Ctrl+Tab (positive) / Ctrl+Shift+Tab (negative). The live prompt is
    /// checked before docs `Workspace::cycle`; IME pending is reported by
    /// docs as `InputPending` without changing the active view.
    pub fn cycle_tabs(&mut self, delta: i32) -> Result<Option<OpenId>, NoteError> {
        if self.prompt.is_some() {
            return Err(NoteError::PromptActive);
        }
        match self.workspace.cycle(delta) {
            Ok(open) => Ok(open),
            Err(Refusal::InputPending(open)) => Err(NoteError::InputPending(open)),
            Err(refusal) => Err(NoteError::Refused(refusal)),
        }
    }
}
