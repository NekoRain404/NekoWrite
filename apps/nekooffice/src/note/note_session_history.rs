//! Pure session guards and body-level undo/redo transitions.
//!
//! Undo/redo are new docs accepted edits: revision advances monotonically and
//! dirty stays true even when the original text is restored. History is per
//! OpenId and never touches save bindings, files or other tabs.

use nekooffice_docs::{ActiveView, OpenId, Refusal, Revision};

use super::note_session::NoteSession;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryOutcome {
    Applied {
        revision: Revision,
        can_undo: bool,
        can_redo: bool,
    },
    NoOp,
    StaleIgnored,
    NoSuchTab,
    PromptBlocked,
    InputPending,
    RevisionExhausted,
    Rejected,
}

impl NoteSession {
    pub(crate) fn check_history(
        &self,
        open: OpenId,
        generation: u64,
    ) -> Result<(), HistoryOutcome> {
        if self.workspace.active() != ActiveView::Document(open) {
            return Err(HistoryOutcome::StaleIgnored);
        }
        if generation == 0 {
            return Err(HistoryOutcome::StaleIgnored);
        }
        let Some(tab) = self.tabs.get(&open) else {
            return Err(HistoryOutcome::NoSuchTab);
        };
        if tab.generation != generation {
            return Err(HistoryOutcome::StaleIgnored);
        }
        if self.prompt.is_some() {
            return Err(HistoryOutcome::PromptBlocked);
        }
        let Some(snapshot) = self.workspace.snapshot(open) else {
            return Err(HistoryOutcome::NoSuchTab);
        };
        if tab.pending.is_some() || snapshot.input_pending {
            return Err(HistoryOutcome::InputPending);
        }
        Ok(())
    }

    pub fn undo(&mut self, open: OpenId, generation: u64) -> HistoryOutcome {
        self.apply_history(open, generation, true)
    }

    pub fn redo(&mut self, open: OpenId, generation: u64) -> HistoryOutcome {
        self.apply_history(open, generation, false)
    }

    fn apply_history(&mut self, open: OpenId, generation: u64, undo: bool) -> HistoryOutcome {
        if let Err(outcome) = self.check_history(open, generation) {
            return outcome;
        }
        let Some(tab) = self.tabs.get(&open) else {
            return HistoryOutcome::NoSuchTab;
        };
        let target = if undo {
            tab.history.peek_undo()
        } else {
            tab.history.peek_redo()
        };
        let Some(target) = target.map(str::to_owned) else {
            return HistoryOutcome::NoOp;
        };
        let old_body = tab.source.body().to_owned();
        match self.workspace.edit(open) {
            Ok(revision) => {
                let Some(tab) = self.tabs.get_mut(&open) else {
                    return HistoryOutcome::NoSuchTab;
                };
                if undo {
                    tab.history.commit_undo(&old_body);
                } else {
                    tab.history.commit_redo(&old_body);
                }
                tab.source.set_body(target);
                HistoryOutcome::Applied {
                    revision,
                    can_undo: tab.history.can_undo(),
                    can_redo: tab.history.can_redo(),
                }
            }
            Err(Refusal::RevisionExhausted(_)) => HistoryOutcome::RevisionExhausted,
            Err(Refusal::InputPending(_)) => HistoryOutcome::InputPending,
            Err(_) => HistoryOutcome::Rejected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{NoteSeed, NoteSession};
    use nekooffice_docs::{DocumentFormat, DocumentId, OpenResult, WriterFormat};

    #[test]
    fn active_workspace_document_without_a_session_tab_is_no_such_tab() {
        let mut session = NoteSession::new(NoteSeed::default());
        let open = match session.workspace.new_document(
            DocumentId::new("note-without-tab"),
            "Untitled MD",
            DocumentFormat::Writer(WriterFormat::Md),
        ) {
            OpenResult::Opened(open) => open,
            other => panic!("unexpected open result: {other:?}"),
        };
        assert_eq!(session.undo(open, 0), HistoryOutcome::StaleIgnored);
        assert_eq!(session.undo(open, 1), HistoryOutcome::NoSuchTab);
        assert_eq!(session.redo(open, 1), HistoryOutcome::NoSuchTab);
    }
}
