//! Shared view assembly for Note and TeX tabs.

use super::note_session::NoteSession;
use super::{ActiveTexView, TabKind, TabTitleKind, TabView};
use nekooffice_docs::{OpenId, WriterFormat};

impl NoteSession {
    pub(super) fn display_for(&self, open: OpenId) -> Option<u64> {
        self.tabs
            .get(&open)
            .map(|tab| tab.display)
            .or_else(|| self.tex_tabs.get(&open).map(|tab| tab.display))
    }

    pub(super) fn kind_for(&self, open: OpenId) -> Option<TabKind> {
        if self.tabs.contains_key(&open) {
            return Some(TabKind::Note);
        }
        self.tex_tabs.contains_key(&open).then_some(TabKind::Tex)
    }

    pub(super) fn title_kind_for(&self, open: OpenId) -> Option<TabTitleKind> {
        if let Some(tab) = self.tabs.get(&open) {
            return Some(tab.title_kind);
        }
        self.tex_tabs.get(&open).map(|tab| tab.title_kind)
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
}
