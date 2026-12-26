//! Opening a read-only TeX project baseline as a bound TeX tab. The verified
//! main file becomes the tab's save target with its creation baseline; no disk
//! alias, history or settings entry is created and each tab revalidates the
//! main file independently.

use nekooffice_docs::{
    ActiveView, CloseProgress, OpenId, OpenResult, Refusal, SaveTargetId, Workspace, WriterFormat,
};
use nekooffice_platform::SelectedFileTarget;
use nekooffice_tex::TexSource;

use super::note_session::{BoundTarget, NoteSession};
use super::note_session_tex::TexTabState;
use super::tex_project::{TexProjectBaselineView, TexProjectMainBinding};
use super::{NoteError, TabTitleKind};

impl NoteSession {
    pub(crate) fn open_tex_project(
        &mut self,
        baseline: TexProjectBaselineView,
        source: TexSource,
        binding: TexProjectMainBinding,
    ) -> Result<OpenId, NoteError> {
        let title = baseline.title().to_owned();
        self.open_tex_project_with_binder(
            baseline,
            title,
            source,
            binding,
            |workspace, open, target| workspace.bind_save_target(open, target),
        )
    }

    /// Open a project member as a bound TeX tab using the origin tab's same
    /// baseline Arc. A target already bound to another TeX tab is refused
    /// before any identity allocation or workspace mutation.
    pub(crate) fn open_tex_project_member(
        &mut self,
        baseline: TexProjectBaselineView,
        title: String,
        source: TexSource,
        binding: TexProjectMainBinding,
    ) -> Result<OpenId, NoteError> {
        self.can_begin_open()?;
        if let Some(existing) = self.select_bound_tex_open_for_target(binding.target()) {
            return Err(NoteError::OpenRejected(OpenResult::AlreadyOpen(existing)));
        }
        self.open_tex_project_with_binder(
            baseline,
            title,
            source,
            binding,
            |workspace, open, target| workspace.bind_save_target(open, target),
        )
    }

    /// Deterministic selection among bound TeX tabs whose raw target equals
    /// `target`: active tab if it matches, else lowest display number then
    /// lowest OpenId. Raw bytes only; no normalization or case folding.
    pub(crate) fn select_bound_tex_open_for_target(
        &self,
        target: &SelectedFileTarget,
    ) -> Option<OpenId> {
        let active = match self.workspace.active() {
            ActiveView::Document(open) => Some(open),
            ActiveView::Page(_) => None,
        };
        let mut best: Option<(u64, OpenId)> = None;
        for (open, tab) in &self.tex_tabs {
            let matches = tab
                .bound_target
                .as_ref()
                .is_some_and(|bound| bound.target.as_os_str() == target.as_os_str());
            if !matches {
                continue;
            }
            if active == Some(*open) {
                return Some(*open);
            }
            let candidate = (tab.display, *open);
            if best.is_none_or(|current| candidate < current) {
                best = Some(candidate);
            }
        }
        best.map(|(_, open)| open)
    }

    pub(crate) fn tex_project_bound_target_matches(
        &self,
        open: OpenId,
        target: &SelectedFileTarget,
    ) -> bool {
        self.tex_tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.as_ref())
            .is_some_and(|bound| bound.target.as_os_str() == target.as_os_str())
    }

    fn open_tex_project_with_binder<F>(
        &mut self,
        baseline: TexProjectBaselineView,
        title: String,
        source: TexSource,
        binding: TexProjectMainBinding,
        bind: F,
    ) -> Result<OpenId, NoteError>
    where
        F: FnOnce(&mut Workspace, OpenId, SaveTargetId) -> Result<(), Refusal>,
    {
        self.can_begin_open()?;
        let (document_id, next_document, next_display) = self.next_identity("tex")?;
        if let Some(existing) = self
            .workspace
            .tabs()
            .into_iter()
            .find(|snapshot| snapshot.doc_id == document_id)
        {
            return Err(NoteError::OpenRejected(OpenResult::AlreadyOpen(
                existing.open,
            )));
        }
        let target_id = SaveTargetId::new(format!("tex-project:{next_document}"));
        match self
            .workspace
            .open_document(document_id, title, WriterFormat::Tex)
        {
            OpenResult::Opened(open) => {
                if let Err(refusal) = bind(&mut self.workspace, open, target_id.clone()) {
                    // A tab is never left half-bound: close the undecorated
                    // workspace tab before any identity or TeX map is touched.
                    if let CloseProgress::Done(closed) = self.workspace.begin_close(open) {
                        for id in closed {
                            self.tabs.remove(&id);
                            self.tex_tabs.remove(&id);
                        }
                    } else {
                        // A fresh clean tab closes immediately; any other
                        // branch still inserts no tex_tabs entry.
                        debug_assert!(false, "fresh project tab must close before binding");
                    }
                    return Err(NoteError::Refused(refusal));
                }
                let (target, file_baseline) = binding.into_parts();
                self.accept_identity(next_document, next_display);
                self.tex_tabs.insert(
                    open,
                    TexTabState {
                        display: next_display,
                        source,
                        pending: None,
                        generation: 0,
                        title_kind: TabTitleKind::Literal,
                        bound_target: Some(BoundTarget {
                            target_id,
                            target,
                            baseline: Some(file_baseline),
                        }),
                        project: Some(baseline),
                    },
                );
                Ok(open)
            }
            OpenResult::InputPending(open) => Err(NoteError::InputPending(open)),
            OpenResult::IdentityExhausted => Err(NoteError::SequenceExhausted),
            other => Err(NoteError::OpenRejected(other)),
        }
    }
}

#[cfg(test)]
#[path = "note_session_tex_project_tests.rs"]
mod tests;
