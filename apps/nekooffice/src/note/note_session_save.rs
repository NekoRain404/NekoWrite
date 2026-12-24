//! Pure session capture and first-save transition for create-only Save.
//!
//! Capture binds the active Markdown tab's kind, revision and immutable
//! assembled bytes. The docs ticket is minted only after the dialog path and
//! state checks pass; Saved/Unknown binding is left to docs `complete_save`.

use nekooffice_docs::{
    ActiveView, OpenId, Refusal, Revision, SaveCompletion, SaveOutcome, SaveTargetId, SaveTicket,
    WriterFormat,
};
use nekooffice_platform::{CreatedFileBaseline, SelectedFileTarget};

use super::note_session::{BoundTarget, NoteSession};
use super::{NoteError, NoteKind};

/// Immutable bytes and identity captured when the first save starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedSave {
    pub open: OpenId,
    pub kind: NoteKind,
    pub revision: Revision,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BoundSaveCapture {
    pub(crate) open: OpenId,
    pub(crate) target_id: SaveTargetId,
    pub(crate) target: SelectedFileTarget,
    pub(crate) baseline: CreatedFileBaseline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoundSaveCaptureError {
    NoActiveDocument,
    TargetMismatch,
    NoBaseline,
    NotDirty,
    Reconciling,
    InputPending,
    PromptActive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BoundSaveBegin {
    Started(SaveTicket),
    TargetMismatch,
    NoBaseline,
    Blocked,
    Refused(Refusal),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FirstSaveStart {
    Started { ticket: SaveTicket, bytes: Vec<u8> },
    Stale,
    Refused(Refusal),
}

impl NoteSession {
    /// Capture the active Markdown tab's kind, revision and assembled bytes.
    pub fn capture_active_save(&self) -> Result<CapturedSave, NoteError> {
        let open = self
            .workspace
            .active_document()
            .ok_or(NoteError::NoActiveDocument)?;
        let snapshot = self
            .workspace
            .snapshot(open)
            .ok_or(NoteError::NoActiveDocument)?;
        let kind = match snapshot.format.writer() {
            Some(WriterFormat::Md) => NoteKind::Md,
            Some(WriterFormat::Mdx) => NoteKind::Mdx,
            _ => return Err(NoteError::NoActiveDocument),
        };
        let tab = self.tabs.get(&open).ok_or(NoteError::NoActiveDocument)?;
        Ok(CapturedSave {
            open,
            kind,
            revision: snapshot.revision,
            bytes: tab.source.assembled().into_bytes(),
        })
    }

    pub(crate) fn tab_display(&self, open: OpenId) -> Option<u64> {
        self.tabs.get(&open).map(|tab| tab.display)
    }

    /// Target-bound state from the docs snapshot for `open`, never inferred
    /// from another (possibly active) tab.
    pub(crate) fn prompt_target_bound(&self, open: OpenId) -> bool {
        self.workspace
            .snapshot(open)
            .is_some_and(|snapshot| snapshot.target.is_some())
    }

    /// Whether the captured doc is still the active, unchanged targetless tab
    /// with no prompt or composition pending. UI dialog/panel/other pending
    /// checks are applied by the caller before this session check.
    pub(crate) fn save_dialog_current(&self, captured: &CapturedSave) -> bool {
        if self.prompt.is_some() || self.workspace.active() != ActiveView::Document(captured.open) {
            return false;
        }
        let Some(tab) = self.tabs.get(&captured.open) else {
            return false;
        };
        if tab.pending.is_some() {
            return false;
        }
        let Some(snapshot) = self.workspace.snapshot(captured.open) else {
            return false;
        };
        if snapshot.target.is_some()
            || snapshot.reconciling
            || snapshot.input_pending
            || snapshot.revision != captured.revision
        {
            return false;
        }
        let kind = match snapshot.format.writer() {
            Some(WriterFormat::Md) => NoteKind::Md,
            Some(WriterFormat::Mdx) => NoteKind::Mdx,
            _ => return false,
        };
        kind == captured.kind
    }

    /// Recheck the captured revision in the same mutable session step that
    /// mints the docs ticket; a stale tab never calls docs or binds a target.
    pub(crate) fn begin_first_save(
        &mut self,
        open: OpenId,
        expected_revision: Revision,
        target: SaveTargetId,
    ) -> FirstSaveStart {
        let Some(snapshot) = self.workspace.snapshot(open) else {
            return FirstSaveStart::Stale;
        };
        if self.workspace.active() != ActiveView::Document(open)
            || !self.tabs.contains_key(&open)
            || self.prompt.is_some()
            || snapshot.input_pending
            || snapshot.reconciling
            || snapshot.target.is_some()
            || snapshot.revision != expected_revision
        {
            return FirstSaveStart::Stale;
        }
        match self.workspace.begin_save_to_new_target(open, target) {
            Ok(ticket) => {
                let bytes = self
                    .tabs
                    .get(&open)
                    .map(|tab| tab.source.assembled().into_bytes())
                    .unwrap_or_default();
                FirstSaveStart::Started { ticket, bytes }
            }
            Err(refusal) => FirstSaveStart::Refused(refusal),
        }
    }

    pub(crate) fn complete_first_save(
        &mut self,
        ticket: SaveTicket,
        outcome: SaveOutcome,
    ) -> SaveCompletion {
        self.workspace.complete_save(ticket, outcome)
    }

    /// Capture the active bound tab's stored target and verified creation
    /// baseline; any target identity mismatch or missing baseline fails closed.
    pub(crate) fn capture_bound_save(&self) -> Result<BoundSaveCapture, BoundSaveCaptureError> {
        let open = self
            .workspace
            .active_document()
            .ok_or(BoundSaveCaptureError::NoActiveDocument)?;
        if self.prompt.is_some() {
            return Err(BoundSaveCaptureError::PromptActive);
        }
        let snapshot = self
            .workspace
            .snapshot(open)
            .ok_or(BoundSaveCaptureError::NoActiveDocument)?;
        let tab = self
            .tabs
            .get(&open)
            .ok_or(BoundSaveCaptureError::NoActiveDocument)?;
        if snapshot.reconciling {
            return Err(BoundSaveCaptureError::Reconciling);
        }
        if snapshot.input_pending || tab.pending.is_some() {
            return Err(BoundSaveCaptureError::InputPending);
        }
        if !snapshot.dirty {
            return Err(BoundSaveCaptureError::NotDirty);
        }
        let target_id = snapshot
            .target
            .as_ref()
            .ok_or(BoundSaveCaptureError::TargetMismatch)?;
        let bound = tab
            .bound_target
            .as_ref()
            .ok_or(BoundSaveCaptureError::TargetMismatch)?;
        if &bound.target_id != target_id {
            return Err(BoundSaveCaptureError::TargetMismatch);
        }
        let baseline = bound
            .baseline
            .clone()
            .ok_or(BoundSaveCaptureError::NoBaseline)?;
        Ok(BoundSaveCapture {
            open,
            target_id: target_id.clone(),
            target: bound.target.clone(),
            baseline,
        })
    }

    /// Recheck the stored target/baseline against docs and mint the normal
    /// bound-save ticket; failure never allocates a worker or touches disk.
    pub(crate) fn begin_bound_save(&mut self, capture: &BoundSaveCapture) -> BoundSaveBegin {
        if self.prompt.is_some() {
            return BoundSaveBegin::Blocked;
        }
        let Some(snapshot) = self.workspace.snapshot(capture.open) else {
            return BoundSaveBegin::TargetMismatch;
        };
        if self.workspace.active() != ActiveView::Document(capture.open)
            || snapshot.target.as_ref() != Some(&capture.target_id)
            || snapshot.reconciling
            || snapshot.input_pending
        {
            return BoundSaveBegin::Blocked;
        }
        let Some(bound) = self
            .tabs
            .get(&capture.open)
            .and_then(|tab| tab.bound_target.as_ref())
        else {
            return BoundSaveBegin::TargetMismatch;
        };
        if bound.target_id != capture.target_id {
            return BoundSaveBegin::TargetMismatch;
        }
        if bound.baseline.is_none() {
            return BoundSaveBegin::NoBaseline;
        }
        match self.workspace.begin_save(capture.open) {
            Ok(ticket) => BoundSaveBegin::Started(ticket),
            Err(refusal) => BoundSaveBegin::Refused(refusal),
        }
    }

    pub(crate) fn bound_target_matches(
        &self,
        open: OpenId,
        target_id: &SaveTargetId,
        baseline: &CreatedFileBaseline,
    ) -> bool {
        self.workspace
            .snapshot(open)
            .is_some_and(|snapshot| snapshot.target.as_ref() == Some(target_id))
            && self
                .tabs
                .get(&open)
                .and_then(|tab| tab.bound_target.as_ref())
                .is_some_and(|bound| {
                    &bound.target_id == target_id && bound.baseline.as_ref() == Some(baseline)
                })
    }

    pub(crate) fn complete_bound_save(
        &mut self,
        ticket: SaveTicket,
        outcome: SaveOutcome,
    ) -> SaveCompletion {
        self.workspace.complete_save(ticket, outcome)
    }

    /// Store the bound target only after docs actually bound the target, for
    /// a first save that reached Saved (baseline present) or Unknown (none).
    pub(crate) fn record_bound_target(
        &mut self,
        open: OpenId,
        target_id: SaveTargetId,
        target: SelectedFileTarget,
        baseline: Option<CreatedFileBaseline>,
    ) -> bool {
        if self.workspace.snapshot(open).and_then(|s| s.target) != Some(target_id.clone()) {
            return false;
        }
        let Some(tab) = self.tabs.get_mut(&open) else {
            return false;
        };
        tab.bound_target = Some(BoundTarget {
            target_id,
            target,
            baseline,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{CompositionOutcome, NoteKind, NoteSeed};
    use nekooffice_docs::{CloseProgress, SaveOutcome, SaveResult};

    fn session_with_edit() -> (NoteSession, OpenId, CapturedSave) {
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_note(NoteKind::Md).expect("md");
        let generation = session.mount_editor(open).expect("mount");
        session
            .edit_from_editor(open, generation, None, "body")
            .expect("edit");
        let captured = session.capture_active_save().expect("capture");
        (session, open, captured)
    }

    #[test]
    fn capture_dialog_state_and_first_ticket_are_guarded() {
        let (mut session, open, captured) = session_with_edit();
        assert_eq!(captured.open, open);
        assert_eq!(captured.bytes, b"body");
        assert_eq!(captured.kind, NoteKind::Md);
        assert_eq!(captured.revision.get(), 1);
        assert!(session.save_dialog_current(&captured));

        let generation = session.tabs[&open].generation;
        session
            .edit_from_editor(open, generation, None, "changed")
            .expect("edit");
        assert!(!session.save_dialog_current(&captured));
        let stale =
            session.begin_first_save(open, captured.revision, SaveTargetId::new("first-save:1"));
        assert_eq!(stale, FirstSaveStart::Stale);
        assert!(!session.workspace.snapshot(open).expect("tab").saving);

        let fresh = session.capture_active_save().expect("fresh capture");
        assert_eq!(
            session
                .composition_started(open, generation)
                .expect("compose"),
            CompositionOutcome::Started(session.pending_token(open).expect("token"))
        );
        assert!(!session.save_dialog_current(&fresh));
        let token = session.pending_token(open).expect("pending");
        let _ = session.composition_ended(open, generation, Some(token));
        assert!(session.save_dialog_current(&fresh));

        let FirstSaveStart::Started { ticket, bytes } =
            session.begin_first_save(open, fresh.revision, SaveTargetId::new("first-save:2"))
        else {
            panic!("expected started first save");
        };
        assert_eq!(bytes, b"changed");
        assert!(session.workspace.snapshot(open).expect("tab").saving);
        let completion = session.complete_first_save(ticket, SaveOutcome::Saved);
        assert_eq!(completion.result, SaveResult::Clean);
        let snapshot = session.workspace.snapshot(open).expect("tab");
        assert!(snapshot.target.is_some());
        assert!(!snapshot.saving);
    }

    #[test]
    fn prompt_live_blocks_dialog_state_and_capture_rejects_no_document() {
        let empty = NoteSession::new(NoteSeed::default());
        assert_eq!(
            empty.capture_active_save(),
            Err(NoteError::NoActiveDocument)
        );
        let (mut session, open, captured) = session_with_edit();
        let prompt = session.begin_close_tab(open).expect("prompt");
        assert!(matches!(prompt, CloseProgress::Prompt(_)));
        assert!(!session.save_dialog_current(&captured));
        let started =
            session.begin_first_save(open, captured.revision, SaveTargetId::new("first-save:3"));
        assert_eq!(started, FirstSaveStart::Stale);
    }
}
