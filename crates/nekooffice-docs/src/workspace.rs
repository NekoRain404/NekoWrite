//! Tab collection and explicit active view (NKO-102, continued from NKO-013).
//!
//! The workspace owns tab order, active page/document selection and renames.
//! Mutations bind to a caller-supplied open identity, never to a hidden window
//! or global active-tab read. Save tickets live in `write_queue`, close rounds
//! in `close_round`.

use crate::close_round::CloseRound;
use crate::document::{
    ActiveView, DocumentFormat, DocumentId, InputToken, OpenId, OpenResult, Page, Refusal,
    Revision, TabSnapshot,
};
use crate::save_binding::{OwnerGeneration, SaveTargetId};
use crate::write_queue::SaveTicket;

pub(crate) struct Tab {
    pub(crate) open: OpenId,
    pub(crate) doc_id: DocumentId,
    pub(crate) title: String,
    pub(crate) format: DocumentFormat,
    pub(crate) revision: Revision,
    pub(crate) saved_revision: Revision,
    pub(crate) target: Option<SaveTargetId>,
    pub(crate) owner: OwnerGeneration,
    pub(crate) input: Option<InputToken>,
    pub(crate) in_flight: Option<SaveTicket>,
    /// Set only by `SaveOutcome::Unknown`. There is deliberately no unlock or
    /// resolution path here: a locked tab refuses new saves, bind/owner
    /// changes and every close set containing it.
    pub(crate) reconcile: Option<SaveTicket>,
}

impl Tab {
    pub(crate) fn dirty(&self) -> bool {
        self.revision > self.saved_revision
    }

    fn snapshot(&self) -> TabSnapshot {
        TabSnapshot {
            open: self.open,
            doc_id: self.doc_id.clone(),
            title: self.title.clone(),
            format: self.format,
            revision: self.revision,
            saved_revision: self.saved_revision,
            target: self.target.clone(),
            owner: self.owner,
            dirty: self.dirty(),
            input_pending: self.input.is_some(),
            saving: self.in_flight.is_some(),
            reconciling: self.reconcile.is_some(),
        }
    }
}

pub struct Workspace {
    pub(crate) tabs: Vec<Tab>,
    pub(crate) active: ActiveView,
    pub(crate) seq: u64,
    pub(crate) round: Option<CloseRound>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            active: ActiveView::Page(Page::Home),
            seq: 0,
            round: None,
        }
    }

    /// Never wraps: exhaustion refuses the next identity instead of reusing a
    /// token, ticket number or open identity that is still observable.
    pub(crate) fn allocate(&mut self) -> Option<u64> {
        let next = self.seq.checked_add(1)?;
        self.seq = next;
        Some(next)
    }

    pub fn active(&self) -> ActiveView {
        self.active
    }

    pub fn active_document(&self) -> Option<OpenId> {
        match self.active {
            ActiveView::Document(open) => Some(open),
            ActiveView::Page(_) => None,
        }
    }

    pub fn tabs(&self) -> Vec<TabSnapshot> {
        self.tabs.iter().map(Tab::snapshot).collect()
    }

    pub fn snapshot(&self, open: OpenId) -> Option<TabSnapshot> {
        self.tabs
            .iter()
            .find(|tab| tab.open == open)
            .map(Tab::snapshot)
    }

    pub(crate) fn tab_index(&self, open: OpenId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.open == open)
    }

    pub(crate) fn active_pending(&self) -> Option<OpenId> {
        let ActiveView::Document(open) = self.active else {
            return None;
        };
        self.tabs
            .iter()
            .find(|tab| tab.open == open && tab.input.is_some())
            .map(|tab| tab.open)
    }

    fn push_tab(
        &mut self,
        open: OpenId,
        doc_id: DocumentId,
        title: String,
        format: DocumentFormat,
    ) -> OpenId {
        self.tabs.push(Tab {
            open,
            doc_id,
            title,
            format,
            revision: Revision::default(),
            saved_revision: Revision::default(),
            target: None,
            owner: OwnerGeneration::FIRST,
            input: None,
            in_flight: None,
            reconcile: None,
        });
        open
    }

    /// Open an existing document. Re-opening its stable identity activates the
    /// tab; a different format is reported and refused rather than silently
    /// changing the open session's format. Formats are always explicit: the
    /// title and its extension are never inspected.
    pub fn open_document(
        &mut self,
        doc_id: impl Into<DocumentId>,
        title: impl Into<String>,
        format: impl Into<DocumentFormat>,
    ) -> OpenResult {
        let (doc_id, title, format) = (doc_id.into(), title.into(), format.into());
        if let Some(index) = self.tabs.iter().position(|tab| tab.doc_id == doc_id) {
            if self.tabs[index].format != format {
                return OpenResult::FormatConflict(
                    self.tabs[index].open,
                    self.tabs[index].format,
                    format,
                );
            }
            let open = self.tabs[index].open;
            if self.active != ActiveView::Document(open) {
                if let Some(active) = self.active_pending() {
                    return OpenResult::InputPending(active);
                }
                self.active = ActiveView::Document(open);
            }
            self.tabs[index].title = title;
            return OpenResult::Activated(open);
        }
        self.add_tab(doc_id, title, format)
    }

    /// Create a tab for a brand-new document with a fresh caller-supplied
    /// identity; reusing an already-open identity is rejected, not activated.
    /// PDFs are open-only and explicitly refused for creation.
    pub fn new_document(
        &mut self,
        doc_id: impl Into<DocumentId>,
        title: impl Into<String>,
        format: impl Into<DocumentFormat>,
    ) -> OpenResult {
        let (doc_id, format) = (doc_id.into(), format.into());
        if !format.allows_new() {
            return OpenResult::CreationNotAllowed(format);
        }
        if let Some(tab) = self.tabs.iter().find(|tab| tab.doc_id == doc_id) {
            return OpenResult::AlreadyOpen(tab.open);
        }
        self.add_tab(doc_id, title.into(), format)
    }

    fn add_tab(&mut self, doc_id: DocumentId, title: String, format: DocumentFormat) -> OpenResult {
        if let Some(active) = self.active_pending() {
            return OpenResult::InputPending(active);
        }
        let Some(raw) = self.allocate() else {
            return OpenResult::IdentityExhausted;
        };
        let open = self.push_tab(OpenId(raw), doc_id, title, format);
        self.active = ActiveView::Document(open);
        OpenResult::Opened(open)
    }

    /// Rename keeps the stable document and open identities and the revision.
    pub fn rename_document(&mut self, doc_id: &DocumentId, title: impl Into<String>) -> bool {
        match self.tabs.iter_mut().find(|tab| &tab.doc_id == doc_id) {
            Some(tab) => {
                tab.title = title.into();
                true
            }
            None => false,
        }
    }

    pub fn activate_document(&mut self, open: OpenId) -> Result<(), Refusal> {
        if self.tab_index(open).is_none() {
            return Err(Refusal::NoSuchTab(open));
        }
        if self.active == ActiveView::Document(open) {
            return Ok(());
        }
        if let Some(active) = self.active_pending() {
            return Err(Refusal::InputPending(active));
        }
        self.active = ActiveView::Document(open);
        Ok(())
    }

    pub fn show_page(&mut self, page: Page) -> Result<(), Refusal> {
        if self.active == ActiveView::Page(page) {
            return Ok(());
        }
        if let Some(active) = self.active_pending() {
            return Err(Refusal::InputPending(active));
        }
        self.active = ActiveView::Page(page);
        Ok(())
    }

    /// Ctrl+Tab (positive) / Ctrl+Shift+Tab (negative), wrapping both ways.
    /// From Home/Templates, forward picks the first tab and backward the last.
    pub fn cycle(&mut self, delta: i32) -> Result<Option<OpenId>, Refusal> {
        if let Some(active) = self.active_pending() {
            return Err(Refusal::InputPending(active));
        }
        if delta == 0 {
            return Ok(self.active_document());
        }
        if self.tabs.is_empty() {
            return Ok(None);
        }
        let index = match self.active {
            ActiveView::Page(_) if delta > 0 => 0,
            ActiveView::Page(_) => self.tabs.len() - 1,
            ActiveView::Document(open) => {
                let len = self.tabs.len() as isize;
                let step = if delta > 0 { 1 } else { -1 };
                let current = self.tab_index(open).map_or(0, |index| index as isize);
                ((current + step + len) % len) as usize
            }
        };
        let open = self.tabs[index].open;
        self.active = ActiveView::Document(open);
        Ok(Some(open))
    }

    pub(crate) fn remove_tab(&mut self, open: OpenId) {
        let Some(index) = self.tab_index(open) else {
            return;
        };
        self.tabs.remove(index);
        if self.active == ActiveView::Document(open) {
            // Closing the active tab prefers the right neighbour, then the left.
            let right = self.tabs.get(index).map(|tab| tab.open);
            let left = index
                .checked_sub(1)
                .and_then(|left| self.tabs.get(left))
                .map(|tab| tab.open);
            self.active = match right.or(left) {
                Some(next) => ActiveView::Document(next),
                None => ActiveView::Page(Page::Home),
            };
        }
    }
}
