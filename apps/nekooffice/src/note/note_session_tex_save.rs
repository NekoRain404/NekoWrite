//! TeX create-only first-save session capture, ticket transition and binding.

use std::ffi::OsStr;

use nekooffice_docs::{
    ActiveView, OpenId, Refusal, Revision, SaveCompletion, SaveOutcome, SaveTargetId, SaveTicket,
    WriterFormat,
};
use nekooffice_migration::escape_inventory_display;
use nekooffice_platform::{CreatedFileBaseline, SelectedFileTarget};

use super::note_session::{BoundTarget, NoteSession};
use super::note_session_save::FirstSaveStart;
use super::{NoteError, TabTitleKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CapturedTexSave {
    pub(crate) open: OpenId,
    pub(crate) revision: Revision,
    pub(crate) bytes: Vec<u8>,
}

impl NoteSession {
    pub(crate) fn capture_active_tex_save(&self) -> Result<CapturedTexSave, NoteError> {
        let open = self
            .workspace
            .active_document()
            .ok_or(NoteError::NoActiveDocument)?;
        let snapshot = self
            .workspace
            .snapshot(open)
            .ok_or(NoteError::NoActiveDocument)?;
        if snapshot.format != WriterFormat::Tex {
            return Err(NoteError::NoActiveDocument);
        }
        if self.prompt.is_some() {
            return Err(NoteError::PromptActive);
        }
        let tab = self
            .tex_tabs
            .get(&open)
            .ok_or(NoteError::NoActiveDocument)?;
        if tab.pending.is_some() || snapshot.input_pending {
            return Err(NoteError::InputPending(open));
        }
        if snapshot.reconciling {
            return Err(NoteError::Refused(Refusal::Reconciling(open)));
        }
        if snapshot.target.is_some() || tab.bound_target.is_some() {
            return Err(NoteError::Refused(Refusal::SaveTargetMismatch(open)));
        }
        Ok(CapturedTexSave {
            open,
            revision: snapshot.revision,
            bytes: tab.source.bytes().to_vec(),
        })
    }

    pub(crate) fn tex_save_dialog_current(&self, captured: &CapturedTexSave) -> bool {
        if self.prompt.is_some() || self.workspace.active() != ActiveView::Document(captured.open) {
            return false;
        }
        let Some(tab) = self.tex_tabs.get(&captured.open) else {
            return false;
        };
        if tab.pending.is_some() || tab.bound_target.is_some() {
            return false;
        }
        let Some(snapshot) = self.workspace.snapshot(captured.open) else {
            return false;
        };
        snapshot.format == WriterFormat::Tex
            && snapshot.target.is_none()
            && !snapshot.reconciling
            && !snapshot.input_pending
            && snapshot.revision == captured.revision
    }

    pub(crate) fn begin_tex_first_save(
        &mut self,
        open: OpenId,
        expected_revision: Revision,
        target: SaveTargetId,
    ) -> FirstSaveStart {
        let Some(snapshot) = self.workspace.snapshot(open) else {
            return FirstSaveStart::Stale;
        };
        let Some(tab) = self.tex_tabs.get(&open) else {
            return FirstSaveStart::Stale;
        };
        if self.workspace.active() != ActiveView::Document(open)
            || self.prompt.is_some()
            || snapshot.format != WriterFormat::Tex
            || snapshot.input_pending
            || snapshot.reconciling
            || snapshot.target.is_some()
            || snapshot.revision != expected_revision
            || tab.pending.is_some()
            || tab.bound_target.is_some()
        {
            return FirstSaveStart::Stale;
        }
        let bytes = tab.source.bytes().to_vec();
        match self.workspace.begin_save_to_new_target(open, target) {
            Ok(ticket) => FirstSaveStart::Started { ticket, bytes },
            Err(refusal) => FirstSaveStart::Refused(refusal),
        }
    }

    pub(crate) fn complete_tex_first_save(
        &mut self,
        ticket: SaveTicket,
        outcome: SaveOutcome,
    ) -> SaveCompletion {
        self.workspace.complete_save(ticket, outcome)
    }

    /// Bind only after docs accepted the same target. Confirmed creation
    /// (`baseline` present) also adopts the escaped target leaf as a literal
    /// title; Unknown stores the binding without claiming a title.
    pub(crate) fn record_tex_bound_target(
        &mut self,
        open: OpenId,
        target_id: SaveTargetId,
        target: SelectedFileTarget,
        baseline: Option<CreatedFileBaseline>,
    ) -> bool {
        let Some(snapshot) = self.workspace.snapshot(open) else {
            return false;
        };
        if snapshot.target.as_ref() != Some(&target_id) {
            return false;
        }
        let doc_id = snapshot.doc_id;
        let confirmed = baseline.is_some();
        if confirmed {
            let title = escape_inventory_display(OsStr::new(target.leaf_str()));
            if !self.workspace.rename_document(&doc_id, title) {
                return false;
            }
        }
        let Some(tab) = self.tex_tabs.get_mut(&open) else {
            return false;
        };
        tab.bound_target = Some(BoundTarget {
            target_id,
            target,
            baseline,
        });
        if confirmed {
            tab.title_kind = TabTitleKind::Literal;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::tex_open::OpenedTex;
    use crate::note::{NoteSeed, NoteSession};
    use nekooffice_tex::TexSource;

    #[test]
    fn capture_keeps_exact_bytes_and_rejects_bound_or_stale_dialog() {
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session
            .open_tex_memory(OpenedTex {
                title: "a.tex".to_owned(),
                source: TexSource::from_bytes(b"a\r\nb").expect("source"),
            })
            .expect("tex");
        let generation = session.mount_editor(open).expect("mount");
        let captured = session.capture_active_tex_save().expect("capture");
        assert_eq!(captured.bytes, b"a\r\nb");
        assert!(session.tex_save_dialog_current(&captured));
        session
            .tex_edit(open, generation, None, "changed")
            .expect("edit");
        assert!(!session.tex_save_dialog_current(&captured));
        assert_eq!(
            session.begin_tex_first_save(
                open,
                captured.revision,
                SaveTargetId::new("tex-first-save:1")
            ),
            FirstSaveStart::Stale
        );
    }
}
