//! Active TeX copy snapshot and dialog-current guard. Copy never binds a
//! target, never mutates Workspace, and preserves exact source bytes.

use std::fmt;

use nekooffice_docs::{ActiveView, OpenId, WriterFormat};
use nekooffice_platform::MAX_SELECTED_FILE_BYTES;

use super::note_session::NoteSession;

/// Immutable bytes and identity captured when Save a copy starts.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct CapturedTexCopy {
    pub(crate) open: OpenId,
    pub(crate) bytes: Vec<u8>,
}

impl fmt::Debug for CapturedTexCopy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CapturedTexCopy")
            .field("open", &self.open)
            .field("bytes_len", &self.bytes.len())
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TexCopyCaptureError {
    NoActiveDocument,
    PromptActive,
    InputPending,
    Reconciling,
    TooLarge,
}

impl NoteSession {
    /// Capture exact `TexSource::bytes()` for the active TeX tab. Bound, clean
    /// and unbound tabs are all allowed; copy does not inspect save targets.
    pub(crate) fn capture_active_tex_copy(&self) -> Result<CapturedTexCopy, TexCopyCaptureError> {
        let open = self
            .workspace
            .active_document()
            .ok_or(TexCopyCaptureError::NoActiveDocument)?;
        let snapshot = self
            .workspace
            .snapshot(open)
            .ok_or(TexCopyCaptureError::NoActiveDocument)?;
        if snapshot.format != WriterFormat::Tex {
            return Err(TexCopyCaptureError::NoActiveDocument);
        }
        if self.prompt.is_some() {
            return Err(TexCopyCaptureError::PromptActive);
        }
        let tab = self
            .tex_tabs
            .get(&open)
            .ok_or(TexCopyCaptureError::NoActiveDocument)?;
        if tab.pending.is_some() || snapshot.input_pending {
            return Err(TexCopyCaptureError::InputPending);
        }
        if snapshot.reconciling {
            return Err(TexCopyCaptureError::Reconciling);
        }
        // Exact stored bytes preserve BOM/CRLF/CR; the editor view is LF-only.
        let bytes = tab.source.bytes().to_vec();
        // Defensive only: TexSource and selected-file limits are both 8 MiB,
        // so a valid TexSource cannot produce a larger capture.
        if bytes.len() > MAX_SELECTED_FILE_BYTES {
            return Err(TexCopyCaptureError::TooLarge);
        }
        Ok(CapturedTexCopy { open, bytes })
    }

    /// Copy is a click-time snapshot, so ordinary edits during the dialog may
    /// change revision/bytes without invalidating it. Prompt, IME pending,
    /// reconciling and a changed active tab still fail closed.
    pub(crate) fn tex_copy_dialog_current(&self, open: OpenId) -> bool {
        if self.prompt.is_some() || self.workspace.active() != ActiveView::Document(open) {
            return false;
        }
        let Some(tab) = self.tex_tabs.get(&open) else {
            return false;
        };
        if tab.pending.is_some() {
            return false;
        }
        let Some(snapshot) = self.workspace.snapshot(open) else {
            return false;
        };
        snapshot.format == WriterFormat::Tex && !snapshot.input_pending && !snapshot.reconciling
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::note_session_save::FirstSaveStart;
    use crate::note::tex_open::OpenedTex;
    use crate::note::{CompositionOutcome, EditOutcome, NoteKind, NoteSeed};
    use nekooffice_docs::{Page, SaveOutcome, SaveTargetId};
    use nekooffice_platform::SelectedFileTarget;
    use nekooffice_tex::TexSource;

    fn opened(title: &str, raw: &[u8]) -> OpenedTex {
        OpenedTex {
            title: title.to_owned(),
            source: TexSource::from_bytes(raw).expect("source"),
        }
    }

    #[test]
    fn capture_keeps_exact_bytes_for_unbound_clean_and_opened_tex() {
        let mut session = NoteSession::new(NoteSeed::default());
        let empty = session.new_tex().expect("new tex");
        assert_eq!(session.capture_active_tex_copy().expect("empty").bytes, b"");
        assert_eq!(empty, session.workspace.active_document().expect("active"));

        let raw = b"\xEF\xBB\xBF\\unknown\r\nX\rY\nZ";
        let open = session
            .open_tex_memory(opened("chapter.tex", raw))
            .expect("open");
        let captured = session.capture_active_tex_copy().expect("opened");
        assert_eq!(captured.open, open);
        assert_eq!(captured.bytes, raw);
        assert!(session.tex_copy_dialog_current(open));
        assert_eq!(
            session.workspace.snapshot(open).expect("snap").title,
            "chapter.tex"
        );
    }

    #[test]
    fn capture_rejects_home_note_and_input_pending_without_mutating_source() {
        let mut session = NoteSession::new(NoteSeed::default());
        session.show_page(Page::Home).expect("home");
        assert_eq!(
            session.capture_active_tex_copy(),
            Err(TexCopyCaptureError::NoActiveDocument)
        );
        let note = session.new_note(NoteKind::Md).expect("note");
        let generation = session.mount_editor(note).expect("mount note");
        session
            .edit_from_editor(note, generation, None, "body")
            .expect("edit note");
        assert_eq!(
            session.capture_active_tex_copy(),
            Err(TexCopyCaptureError::NoActiveDocument)
        );

        let tex = session.new_tex().expect("tex");
        let generation = session.mount_editor(tex).expect("mount tex");
        assert!(matches!(
            session.tex_edit(tex, generation, None, "body"),
            Ok(EditOutcome::Applied { .. })
        ));
        assert!(matches!(
            session.tex_composition_started(tex, generation),
            Ok(CompositionOutcome::Started(_))
        ));
        assert_eq!(
            session.capture_active_tex_copy(),
            Err(TexCopyCaptureError::InputPending)
        );
        assert_eq!(
            session.workspace.snapshot(tex).expect("snap").title,
            "Untitled LaTeX"
        );
    }

    #[test]
    fn reconciling_rejects_copy_while_edit_during_dialog_is_a_snapshot() {
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_tex().expect("tex");
        let generation = session.mount_editor(open).expect("mount");
        assert!(matches!(
            session.tex_edit(open, generation, None, "first"),
            Ok(EditOutcome::Applied { .. })
        ));
        let captured = session.capture_active_tex_save().expect("capture save");
        let target_id = SaveTargetId::new("tex-first-save:copy-unit");
        let FirstSaveStart::Started { ticket, .. } =
            session.begin_tex_first_save(open, captured.revision, target_id)
        else {
            panic!("first save should start");
        };
        session.complete_tex_first_save(ticket, SaveOutcome::Unknown);

        let copy = session.capture_active_tex_copy();
        // Unknown enters reconciling; copy must fail closed.
        assert_eq!(copy, Err(TexCopyCaptureError::Reconciling));

        let mut session = NoteSession::new(NoteSeed::default());
        let open = session
            .open_tex_memory(opened("a.tex", b"a\r\nb"))
            .expect("open");
        let generation = session.mount_editor(open).expect("mount");
        assert!(session.tex_copy_dialog_current(open));
        assert!(matches!(
            session.tex_edit(open, generation, None, "a\nX\nb"),
            Ok(EditOutcome::Applied { .. })
        ));
        assert!(
            session.tex_copy_dialog_current(open),
            "revision/bytes changes are allowed for a click-time snapshot"
        );
        let token = match session.tex_composition_started(open, generation) {
            Ok(CompositionOutcome::Started(token)) => token,
            other => panic!("composition: {other:?}"),
        };
        assert!(!session.tex_copy_dialog_current(open));
        session
            .tex_composition_ended(open, generation, Some(token))
            .expect("end");
        assert!(session.tex_copy_dialog_current(open));
        assert_eq!(session.tex_tabs[&open].bound_target, None);
    }

    #[test]
    fn session_only_bound_no_baseline_is_defensive_not_production() {
        // Direct session construction only: production first-save Saved always
        // stores a baseline, while Unknown enters reconciling. This state is
        // used only to verify the defensive bound-no-baseline copy allowance.
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_tex().expect("tex");
        let generation = session.mount_editor(open).expect("mount");
        assert!(matches!(
            session.tex_edit(open, generation, None, "body"),
            Ok(EditOutcome::Applied { .. })
        ));
        let captured = session.capture_active_tex_save().expect("capture");
        let target_id = SaveTargetId::new("tex-first-save:session-no-baseline");
        let FirstSaveStart::Started { ticket, .. } =
            session.begin_tex_first_save(open, captured.revision, target_id.clone())
        else {
            panic!("ticket");
        };
        session.complete_tex_first_save(ticket, SaveOutcome::Saved);
        let target =
            SelectedFileTarget::new_tex("/tmp/session-only-no-baseline.tex").expect("target");
        assert!(session.record_tex_bound_target(open, target_id, target, None));
        let snapshot = session.workspace.snapshot(open).expect("snap");
        assert!(snapshot.target.is_some());
        assert!(!snapshot.reconciling);
        assert_eq!(
            session.tex_tabs[&open]
                .bound_target
                .as_ref()
                .unwrap()
                .baseline,
            None
        );
        assert_eq!(
            session.capture_active_tex_copy().expect("copy").bytes,
            b"body"
        );
    }
}
