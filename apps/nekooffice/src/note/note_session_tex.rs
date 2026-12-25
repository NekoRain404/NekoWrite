//! TeX-only session transitions. TeX tabs live in their own map so every
//! existing Note save/copy/history/disk path still sees no NoteTabState.

use nekooffice_docs::{ActiveView, InputToken, OpenId, OpenResult, Refusal, WriterFormat};
use nekooffice_tex::TexSource;

use super::note_session::BoundTarget;
use super::note_session::NoteSession;
use super::{CompositionOutcome, EditOutcome, HistoryOutcome, NoteError, TabTitleKind};

pub(super) struct TexTabState {
    pub(super) display: u64,
    pub(super) source: TexSource,
    pub(super) pending: Option<InputToken>,
    pub(super) generation: u64,
    pub(super) title_kind: TabTitleKind,
    pub(super) bound_target: Option<BoundTarget>,
    pub(super) project: Option<crate::note::tex_project::TexProjectBaselineView>,
}

impl NoteSession {
    pub fn new_tex(&mut self) -> Result<OpenId, NoteError> {
        self.can_begin_open()?;
        let (document_id, next_document, next_display) = self.next_identity("tex")?;
        match self
            .workspace
            .new_document(document_id, "Untitled LaTeX", WriterFormat::Tex)
        {
            OpenResult::Opened(open) => {
                self.accept_identity(next_document, next_display);
                self.tex_tabs.insert(
                    open,
                    TexTabState {
                        display: next_display,
                        source: TexSource::new_blank(),
                        pending: None,
                        generation: 0,
                        title_kind: TabTitleKind::TexUntitled,
                        bound_target: None,
                        project: None,
                    },
                );
                Ok(open)
            }
            OpenResult::InputPending(open) => Err(NoteError::InputPending(open)),
            OpenResult::IdentityExhausted => Err(NoteError::SequenceExhausted),
            other => Err(NoteError::OpenRejected(other)),
        }
    }

    fn check_tex_editor(&self, open: OpenId, generation: u64) -> Result<(), NoteError> {
        if self.workspace.active() != ActiveView::Document(open) {
            return Err(NoteError::StaleEditor);
        }
        let Some(tab) = self.tex_tabs.get(&open) else {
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

    pub fn tex_edit(
        &mut self,
        open: OpenId,
        generation: u64,
        token: Option<InputToken>,
        text: &str,
    ) -> Result<EditOutcome, NoteError> {
        self.check_tex_editor(open, generation)?;
        let Some(tab) = self.tex_tabs.get(&open) else {
            return Err(NoteError::StaleEditor);
        };
        let current_pending = tab.pending;
        match current_pending {
            Some(current) => {
                if token != Some(current) {
                    return Err(NoteError::StaleInput(open));
                }
                let prepared = match tab.source.prepare_change(text) {
                    Ok(prepared) => prepared,
                    Err(_) => return Err(NoteError::EditRefused(open)),
                };
                if prepared.is_unchanged() {
                    return Ok(EditOutcome::Unchanged);
                }
                match self.workspace.commit_input(open, current) {
                    Ok(revision) => {
                        let tab = self.tex_tabs.get_mut(&open).ok_or(NoteError::StaleEditor)?;
                        tab.pending = None;
                        tab.source.commit_prepared(prepared);
                        Ok(EditOutcome::Applied {
                            revision,
                            committed_input: true,
                        })
                    }
                    Err(refusal) => {
                        let still_pending = self
                            .workspace
                            .snapshot(open)
                            .is_some_and(|snap| snap.input_pending);
                        if !still_pending && let Some(tab) = self.tex_tabs.get_mut(&open) {
                            tab.pending = None;
                        }
                        Err(match refusal {
                            Refusal::StaleInput(_) => NoteError::StaleInput(open),
                            other => NoteError::Refused(other),
                        })
                    }
                }
            }
            None => {
                if token.is_some() {
                    return Err(NoteError::StaleInput(open));
                }
                let prepared = match tab.source.prepare_change(text) {
                    Ok(prepared) => prepared,
                    Err(_) => return Err(NoteError::EditRefused(open)),
                };
                if prepared.is_unchanged() {
                    return Ok(EditOutcome::Unchanged);
                }
                match self.workspace.edit(open) {
                    Ok(revision) => {
                        let tab = self.tex_tabs.get_mut(&open).ok_or(NoteError::StaleEditor)?;
                        tab.source.commit_prepared(prepared);
                        Ok(EditOutcome::Applied {
                            revision,
                            committed_input: false,
                        })
                    }
                    Err(refusal) => Err(NoteError::Refused(refusal)),
                }
            }
        }
    }

    pub fn tex_composition_started(
        &mut self,
        open: OpenId,
        generation: u64,
    ) -> Result<CompositionOutcome, NoteError> {
        self.check_tex_editor(open, generation)?;
        let Some(tab) = self.tex_tabs.get(&open) else {
            return Err(NoteError::StaleEditor);
        };
        if tab.pending.is_some() {
            return Ok(CompositionOutcome::AlreadyPending);
        }
        match self.workspace.begin_input(open) {
            Ok(token) => {
                let tab = self.tex_tabs.get_mut(&open).ok_or(NoteError::StaleEditor)?;
                tab.pending = Some(token);
                Ok(CompositionOutcome::Started(token))
            }
            Err(Refusal::AlreadyPending(_)) => Ok(CompositionOutcome::AlreadyPending),
            Err(refusal) => Err(NoteError::Refused(refusal)),
        }
    }

    pub fn tex_composition_ended(
        &mut self,
        open: OpenId,
        generation: u64,
        token: Option<InputToken>,
    ) -> Result<CompositionOutcome, NoteError> {
        self.check_tex_editor(open, generation)?;
        let Some(tab) = self.tex_tabs.get(&open) else {
            return Err(NoteError::StaleEditor);
        };
        let Some(current) = tab.pending else {
            return if token.is_some() {
                Err(NoteError::StaleInput(open))
            } else {
                Ok(CompositionOutcome::Unchanged)
            };
        };
        if token != Some(current) {
            return Err(NoteError::StaleInput(open));
        }
        if self.workspace.cancel_input(open, current) {
            let tab = self.tex_tabs.get_mut(&open).ok_or(NoteError::StaleEditor)?;
            tab.pending = None;
            Ok(CompositionOutcome::Cancelled)
        } else {
            Err(NoteError::StaleInput(open))
        }
    }

    fn check_tex_history(&self, open: OpenId, generation: u64) -> Result<(), HistoryOutcome> {
        if self.workspace.active() != ActiveView::Document(open) {
            return Err(HistoryOutcome::StaleIgnored);
        }
        if generation == 0 {
            return Err(HistoryOutcome::StaleIgnored);
        }
        let Some(tab) = self.tex_tabs.get(&open) else {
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

    pub fn tex_undo(&mut self, open: OpenId, generation: u64) -> HistoryOutcome {
        self.apply_tex_history(open, generation, true)
    }

    pub fn tex_redo(&mut self, open: OpenId, generation: u64) -> HistoryOutcome {
        self.apply_tex_history(open, generation, false)
    }

    fn apply_tex_history(&mut self, open: OpenId, generation: u64, undo: bool) -> HistoryOutcome {
        if let Err(outcome) = self.check_tex_history(open, generation) {
            return outcome;
        }
        let Some(tab) = self.tex_tabs.get(&open) else {
            return HistoryOutcome::NoSuchTab;
        };
        let available = if undo {
            tab.source.can_undo()
        } else {
            tab.source.can_redo()
        };
        if !available {
            return HistoryOutcome::NoOp;
        }
        let revision = match self.workspace.edit(open) {
            Ok(revision) => revision,
            Err(refusal) => return map_tex_history_refusal(refusal),
        };
        let Some(tab) = self.tex_tabs.get_mut(&open) else {
            return HistoryOutcome::NoSuchTab;
        };
        let moved = if undo {
            tab.source.undo()
        } else {
            tab.source.redo()
        };
        debug_assert!(moved, "history guard and availability must agree");
        HistoryOutcome::Applied {
            revision,
            can_undo: tab.source.can_undo(),
            can_redo: tab.source.can_redo(),
        }
    }
}

fn map_tex_history_refusal(refusal: Refusal) -> HistoryOutcome {
    match refusal {
        Refusal::RevisionExhausted(_) => HistoryOutcome::RevisionExhausted,
        Refusal::InputPending(_) => HistoryOutcome::InputPending,
        _ => HistoryOutcome::Rejected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{NoteSeed, NoteSession};

    #[test]
    fn workspace_history_refusals_map_to_exact_tex_outcomes() {
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_tex().expect("tex");
        assert_eq!(
            map_tex_history_refusal(Refusal::RevisionExhausted(open)),
            HistoryOutcome::RevisionExhausted
        );
        assert_eq!(
            map_tex_history_refusal(Refusal::InputPending(open)),
            HistoryOutcome::InputPending
        );
        assert_eq!(
            map_tex_history_refusal(Refusal::NoSuchTab(open)),
            HistoryOutcome::Rejected
        );
    }
}
