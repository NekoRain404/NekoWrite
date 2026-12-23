//! Pure note session state: docs `Workspace` owns tabs/revisions/dirty/input
//! tokens/close rounds, while this module maps each `OpenId` to its fixed
//! `NoteSource` body fact source and stable display number.
//!
//! Callback transitions take explicit `OpenId`, editor generation and tokens
//! and return an explicit `Result`; rejected transitions leave the accepted
//! body, revision and live prompt untouched.

use std::collections::HashMap;

use nekooffice_docs::{
    ActiveView, ClosePrompt, DocumentId, InputToken, OpenId, OpenResult, Page, Refusal,
    TabSnapshot, Workspace,
};
use nekooffice_note::NoteSource;

use crate::note::{
    ActiveNoteView, CompositionOutcome, EditOutcome, NoteError, NoteKind, NoteSeed, NoteView,
    PromptView, TabView,
};

pub(super) struct NoteTabState {
    display: u64,
    pub(super) source: NoteSource,
    pending: Option<InputToken>,
    generation: u64,
    opened_copy: bool,
}

pub(super) struct PromptState {
    pub(super) prompt: ClosePrompt,
    pub(super) window: bool,
}

pub struct NoteSession {
    pub(super) workspace: Workspace,
    pub(super) tabs: HashMap<OpenId, NoteTabState>,
    next_document_seq: u64,
    next_display_number: u64,
    next_editor_generation: u64,
    pub(super) prompt: Option<PromptState>,
    reject_next_edit: bool,
}

impl NoteSession {
    pub fn new(seed: NoteSeed) -> Self {
        Self {
            workspace: Workspace::new(),
            tabs: HashMap::new(),
            next_document_seq: seed.documents,
            next_display_number: seed.displays,
            next_editor_generation: 0,
            prompt: None,
            reject_next_edit: false,
        }
    }

    pub fn with_edit_refusal_once(mut self) -> Self {
        self.reject_next_edit = true;
        self
    }

    pub fn active(&self) -> ActiveView {
        self.workspace.active()
    }

    pub fn view(&self) -> NoteView {
        let tabs = self
            .workspace
            .tabs()
            .into_iter()
            .filter_map(|snap| self.tab_view(&snap))
            .collect();
        let active = self.workspace.active();
        let active_doc = match active {
            ActiveView::Document(open) => self
                .workspace
                .snapshot(open)
                .and_then(|snap| self.active_doc_view(&snap)),
            ActiveView::Page(_) => None,
        };
        let prompt = self.prompt.as_ref().and_then(|state| {
            let display = self.tabs.get(&state.prompt.target)?.display;
            Some(PromptView {
                token: state.prompt.token,
                target: state.prompt.target,
                display,
                title: state.prompt.title.clone(),
                window: state.window,
            })
        });
        NoteView {
            active,
            tabs,
            active_doc,
            prompt,
        }
    }

    fn tab_view(&self, snap: &TabSnapshot) -> Option<TabView> {
        let tab = self.tabs.get(&snap.open)?;
        Some(TabView {
            open: snap.open,
            display: tab.display,
            title: snap.title.clone(),
            dirty: snap.dirty,
            input_pending: snap.input_pending,
            revision: snap.revision,
        })
    }

    fn active_doc_view(&self, snap: &TabSnapshot) -> Option<ActiveNoteView> {
        let tab = self.tabs.get(&snap.open)?;
        Some(ActiveNoteView {
            open: snap.open,
            display: tab.display,
            title: snap.title.clone(),
            body: tab.source.body().to_owned(),
            assembled: tab.source.assembled(),
            dirty: snap.dirty,
            input_pending: snap.input_pending,
            revision: snap.revision,
            opened_copy: tab.opened_copy,
        })
    }

    pub fn pending_token(&self, open: OpenId) -> Option<InputToken> {
        self.tabs.get(&open).and_then(|tab| tab.pending)
    }

    /// Attach an editor mount generation; stale mounts cannot write into a
    /// newer editor for the same open identity.
    pub fn mount_editor(&mut self, open: OpenId) -> Option<u64> {
        if self.workspace.active() != ActiveView::Document(open) {
            return None;
        }
        self.tabs.get(&open)?;
        let next = self.next_editor_generation.checked_add(1)?;
        self.next_editor_generation = next;
        self.tabs.get_mut(&open)?.generation = next;
        Some(next)
    }

    fn active_pending(&self) -> Option<OpenId> {
        let open = self.workspace.active_document()?;
        self.workspace
            .snapshot(open)
            .is_some_and(|snap| snap.input_pending)
            .then_some(open)
    }

    fn check_editor(&self, open: OpenId, generation: u64) -> Result<(), NoteError> {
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

    pub fn can_begin_open(&self) -> Result<(), NoteError> {
        if self.prompt.is_some() {
            return Err(NoteError::PromptActive);
        }
        if let Some(open) = self.active_pending() {
            return Err(NoteError::InputPending(open));
        }
        Ok(())
    }

    pub fn new_note(&mut self, kind: NoteKind) -> Result<OpenId, NoteError> {
        let title = kind.title().to_owned();
        self.create_note(kind, title, None, false)
    }

    /// Open an explicitly picked file as an in-memory copy. `title` is the
    /// already-escaped display title from the parser; it is never re-escaped.
    pub fn open_source(
        &mut self,
        kind: NoteKind,
        title: impl Into<String>,
        source: &str,
    ) -> Result<OpenId, NoteError> {
        self.create_note(kind, title.into(), Some(source), true)
    }

    fn create_note(
        &mut self,
        kind: NoteKind,
        title: String,
        source: Option<&str>,
        opened_copy: bool,
    ) -> Result<OpenId, NoteError> {
        self.can_begin_open()?;
        let next_document = self
            .next_document_seq
            .checked_add(1)
            .ok_or(NoteError::SequenceExhausted)?;
        let next_display = self
            .next_display_number
            .checked_add(1)
            .ok_or(NoteError::SequenceExhausted)?;
        let document_id = DocumentId::new(format!("note-{next_document}"));
        match self
            .workspace
            .new_document(document_id, title, kind.document_format())
        {
            OpenResult::Opened(open) => {
                self.next_document_seq = next_document;
                self.next_display_number = next_display;
                let source = match source {
                    Some(source) => NoteSource::from_source(source),
                    None => NoteSource::blank(),
                };
                self.tabs.insert(
                    open,
                    NoteTabState {
                        display: next_display,
                        source,
                        pending: None,
                        generation: 0,
                        opened_copy,
                    },
                );
                Ok(open)
            }
            OpenResult::InputPending(open) => Err(NoteError::InputPending(open)),
            OpenResult::IdentityExhausted => Err(NoteError::SequenceExhausted),
            other => Err(NoteError::OpenRejected(other)),
        }
    }

    pub fn show_page(&mut self, page: Page) -> Result<(), NoteError> {
        if self.prompt.is_some() {
            return Err(NoteError::PromptActive);
        }
        match self.workspace.show_page(page) {
            Ok(()) => Ok(()),
            Err(Refusal::InputPending(open)) => Err(NoteError::InputPending(open)),
            Err(refusal) => Err(NoteError::Refused(refusal)),
        }
    }

    pub fn activate(&mut self, open: OpenId) -> Result<(), NoteError> {
        if self.prompt.is_some() {
            return Err(NoteError::PromptActive);
        }
        match self.workspace.activate_document(open) {
            Ok(()) => Ok(()),
            Err(Refusal::InputPending(pending)) => Err(NoteError::InputPending(pending)),
            Err(refusal) => Err(NoteError::Refused(refusal)),
        }
    }

    pub fn edit_from_editor(
        &mut self,
        open: OpenId,
        generation: u64,
        token: Option<InputToken>,
        text: &str,
    ) -> Result<EditOutcome, NoteError> {
        self.check_editor(open, generation)?;
        if self.reject_next_edit {
            self.reject_next_edit = false;
            if let Ok(token) = self.workspace.begin_input(open) {
                let _ = self.workspace.cancel_input(open, token);
                if let Err(refusal) = self.workspace.commit_input(open, token) {
                    return Err(match refusal {
                        Refusal::StaleInput(_) => NoteError::StaleInput(open),
                        other => NoteError::Refused(other),
                    });
                }
            }
        }
        let Some(tab) = self.tabs.get(&open) else {
            return Err(NoteError::StaleEditor);
        };
        let current_body = tab.source.body().to_owned();
        match tab.pending {
            Some(current) => {
                if token != Some(current) {
                    return Err(NoteError::StaleInput(open));
                }
                if text == current_body {
                    // Pending same-value onChange keeps the token untouched;
                    // the composition end decides whether it cancels.
                    return Ok(EditOutcome::Unchanged);
                }
                match self.workspace.commit_input(open, current) {
                    Ok(revision) => {
                        let tab = self.tabs.get_mut(&open).ok_or(NoteError::StaleEditor)?;
                        tab.pending = None;
                        tab.source.set_body(text);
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
                        if !still_pending && let Some(tab) = self.tabs.get_mut(&open) {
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
                if text == current_body {
                    return Ok(EditOutcome::Unchanged);
                }
                match self.workspace.edit(open) {
                    Ok(revision) => {
                        let tab = self.tabs.get_mut(&open).ok_or(NoteError::StaleEditor)?;
                        tab.source.set_body(text);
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

    pub fn composition_started(
        &mut self,
        open: OpenId,
        generation: u64,
    ) -> Result<CompositionOutcome, NoteError> {
        self.check_editor(open, generation)?;
        let Some(tab) = self.tabs.get(&open) else {
            return Err(NoteError::StaleEditor);
        };
        if tab.pending.is_some() {
            return Ok(CompositionOutcome::AlreadyPending);
        }
        match self.workspace.begin_input(open) {
            Ok(token) => {
                let tab = self.tabs.get_mut(&open).ok_or(NoteError::StaleEditor)?;
                tab.pending = Some(token);
                Ok(CompositionOutcome::Started(token))
            }
            Err(Refusal::AlreadyPending(_)) => Ok(CompositionOutcome::AlreadyPending),
            Err(refusal) => Err(NoteError::Refused(refusal)),
        }
    }

    pub fn composition_ended(
        &mut self,
        open: OpenId,
        generation: u64,
        token: Option<InputToken>,
    ) -> Result<CompositionOutcome, NoteError> {
        self.check_editor(open, generation)?;
        let Some(tab) = self.tabs.get(&open) else {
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
            let tab = self.tabs.get_mut(&open).ok_or(NoteError::StaleEditor)?;
            tab.pending = None;
            Ok(CompositionOutcome::Cancelled)
        } else {
            Err(NoteError::StaleInput(open))
        }
    }
}
