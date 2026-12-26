//! Shared view assembly for Note and TeX tabs.

use super::note_session::NoteSession;
use super::{ActiveTexView, ActiveWriterView, TabKind, TabTitleKind, TabView};
use nekooffice_docs::{OpenId, Revision, WriterFormat};

impl std::fmt::Debug for ActiveWriterView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "ActiveWriterView {{ open: {:?}, display: {}, title_len: {}, format: {:?}, preview_len: {}, truncated: {}, source_bytes_len: {} }}",
            self.open,
            self.display,
            self.title.len(),
            self.format,
            self.preview.len(),
            self.truncated,
            self.source_bytes_len
        )
    }
}

impl NoteSession {
    pub(super) fn display_for(&self, open: OpenId) -> Option<u64> {
        self.tabs
            .get(&open)
            .map(|tab| tab.display)
            .or_else(|| self.tex_tabs.get(&open).map(|tab| tab.display))
            .or_else(|| self.writer_tabs.get(&open).map(|tab| tab.display))
    }

    pub(super) fn kind_for(&self, open: OpenId) -> Option<TabKind> {
        if self.tabs.contains_key(&open) {
            return Some(TabKind::Note);
        }
        if self.tex_tabs.contains_key(&open) {
            return Some(TabKind::Tex);
        }
        self.writer_tabs
            .contains_key(&open)
            .then_some(TabKind::Writer)
    }

    pub(super) fn title_kind_for(&self, open: OpenId) -> Option<TabTitleKind> {
        if let Some(tab) = self.tabs.get(&open) {
            return Some(tab.title_kind);
        }
        if let Some(tab) = self.tex_tabs.get(&open) {
            return Some(tab.title_kind);
        }
        self.writer_tabs.get(&open).map(|_| TabTitleKind::Literal)
    }

    pub(super) fn tex_tab_view(&self, snapshot: &nekooffice_docs::TabSnapshot) -> Option<TabView> {
        if snapshot.format != WriterFormat::Tex {
            return None;
        }
        let tab = self.tex_tabs.get(&snapshot.open)?;
        Some(TabView {
            open: snapshot.open,
            display: tab.display,
            kind: TabKind::Tex,
            title_kind: tab.title_kind,
            title: snapshot.title.clone(),
            dirty: snapshot.dirty,
            input_pending: snapshot.input_pending,
            revision: snapshot.revision,
            target_bound: snapshot.target.is_some(),
            reconciling: snapshot.reconciling,
        })
    }

    pub(super) fn tex_active_view(&self, open: OpenId) -> Option<ActiveTexView> {
        let tab = self.tex_tabs.get(&open)?;
        let snapshot = self.workspace.snapshot(open)?;
        let baseline_available = snapshot.target.as_ref().is_some_and(|target_id| {
            tab.bound_target
                .as_ref()
                .is_some_and(|bound| &bound.target_id == target_id && bound.baseline.is_some())
        });
        Some(ActiveTexView {
            open,
            display: tab.display,
            text: tab.source.view().to_owned(),
            revision: snapshot.revision,
            dirty: snapshot.dirty,
            input_pending: snapshot.input_pending,
            can_undo: tab.source.can_undo(),
            can_redo: tab.source.can_redo(),
            target_bound: snapshot.target.is_some(),
            reconciling: snapshot.reconciling,
            baseline_available,
            project: tab.project.clone(),
        })
    }

    pub(super) fn writer_tab_view(
        &self,
        snapshot: &nekooffice_docs::TabSnapshot,
    ) -> Option<TabView> {
        if snapshot.format != WriterFormat::Doc {
            return None;
        }
        let tab = self.writer_tabs.get(&snapshot.open)?;
        Some(TabView {
            open: snapshot.open,
            display: tab.display,
            kind: TabKind::Writer,
            title_kind: TabTitleKind::Literal,
            title: snapshot.title.clone(),
            dirty: false,
            input_pending: false,
            revision: Revision::default(),
            target_bound: false,
            reconciling: false,
        })
    }

    pub(super) fn writer_active_view(&self, open: OpenId) -> Option<ActiveWriterView> {
        let snapshot = self.workspace.snapshot(open)?;
        if snapshot.format != WriterFormat::Doc {
            return None;
        }
        let tab = self.writer_tabs.get(&open)?;
        Some(ActiveWriterView {
            open,
            display: tab.display,
            title: snapshot.title.clone(),
            format: tab.format,
            preview: tab.preview.clone(),
            truncated: tab.truncated,
            source_bytes_len: tab.original.len(),
        })
    }
}
