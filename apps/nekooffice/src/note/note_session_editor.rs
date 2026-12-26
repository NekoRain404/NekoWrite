//! Editor mount/pending helpers split from `NoteSession` to keep the shared
//! session state file within its line budget.

use nekooffice_docs::{ActiveView, InputToken, OpenId};

use super::NoteError;
use super::note_session::NoteSession;

impl NoteSession {
    pub fn pending_token(&self, open: OpenId) -> Option<InputToken> {
        self.tabs
            .get(&open)
            .and_then(|tab| tab.pending)
            .or_else(|| self.tex_tabs.get(&open).and_then(|tab| tab.pending))
    }

    /// Attach an editor mount generation; stale mounts cannot write into a
    /// newer editor for the same open identity.
    pub fn mount_editor(&mut self, open: OpenId) -> Option<u64> {
        if self.workspace.active() != ActiveView::Document(open) {
            return None;
        }
        if self.tabs.contains_key(&open) {
            let next = self.next_editor_generation.checked_add(1)?;
            self.next_editor_generation = next;
            self.tabs.get_mut(&open)?.generation = next;
            return Some(next);
        }
        if self.tex_tabs.contains_key(&open) {
            let next = self.next_editor_generation.checked_add(1)?;
            self.next_editor_generation = next;
            self.tex_tabs.get_mut(&open)?.generation = next;
            return Some(next);
        }
        None
    }

    pub(super) fn active_pending(&self) -> Option<OpenId> {
        let open = self.workspace.active_document()?;
        self.workspace
            .snapshot(open)
            .is_some_and(|snap| snap.input_pending)
            .then_some(open)
    }

    pub(super) fn check_editor(&self, open: OpenId, generation: u64) -> Result<(), NoteError> {
        if self.workspace.active() != ActiveView::Document(open) {
            return Err(NoteError::StaleEditor);
        }
        let Some(tab) = self.tabs.get(&open) else {
            return Err(NoteError::StaleEditor);
        };
        if generation == 0 || tab.generation != generation {
            return Err(NoteError::StaleEditor);
        }
        if self
            .prompt
            .as_ref()
            .is_some_and(|state| !state.window && state.prompt.target != open)
        {
            return Err(NoteError::PromptBlocksEdit);
        }
        Ok(())
    }
}
