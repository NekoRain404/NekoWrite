//! Bound-target replacement capture, docs ticket and baseline updates for TeX.

use std::fmt;

use nekooffice_docs::{
    ActiveView, OpenId, Refusal, Revision, SaveCompletion, SaveOutcome, SaveResult, SaveTargetId,
    SaveTicket, WriterFormat,
};
use nekooffice_platform::{CreatedFileBaseline, MAX_SELECTED_FILE_BYTES, SelectedFileTarget};

use super::note_session::NoteSession;
use super::note_session_replace::{BoundSaveBegin, BoundSaveCaptureError};

/// Immutable bound TeX bytes and identity captured before replacement.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct TexBoundSaveCapture {
    pub(crate) open: OpenId,
    pub(crate) target_id: SaveTargetId,
    pub(crate) target: SelectedFileTarget,
    pub(crate) baseline: CreatedFileBaseline,
    pub(crate) revision: Revision,
    pub(crate) owner: nekooffice_docs::OwnerGeneration,
    pub(crate) bytes: Vec<u8>,
}

impl fmt::Debug for TexBoundSaveCapture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TexBoundSaveCapture")
            .field("open", &self.open)
            .field("target_len", &self.target.as_os_str().len())
            .field("baseline", &self.baseline)
            .field("revision", &self.revision)
            .field("owner", &self.owner.get())
            .field("bytes_len", &self.bytes.len())
            .finish()
    }
}

impl NoteSession {
    /// Capture the active bound TeX tab without parsing or normalizing bytes.
    /// A missing verified baseline or a changed target fails closed.
    pub(crate) fn capture_active_tex_bound_save(
        &self,
    ) -> Result<TexBoundSaveCapture, BoundSaveCaptureError> {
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
        if snapshot.format != WriterFormat::Tex {
            return Err(BoundSaveCaptureError::NoActiveDocument);
        }
        let tab = self
            .tex_tabs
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
        // Keep the exact stored bytes: view text is LF-normalized and must not
        // be used for replacement.
        let bytes = tab.source.bytes().to_vec();
        if bytes.len() > MAX_SELECTED_FILE_BYTES {
            return Err(BoundSaveCaptureError::TooLarge);
        }
        Ok(TexBoundSaveCapture {
            open,
            target_id: target_id.clone(),
            target: bound.target.clone(),
            baseline,
            revision: snapshot.revision,
            owner: snapshot.owner,
            bytes,
        })
    }

    /// Recheck the captured identity and mint the one docs save ticket.
    pub(crate) fn begin_tex_bound_save(&mut self, capture: &TexBoundSaveCapture) -> BoundSaveBegin {
        if self.prompt.is_some() {
            return BoundSaveBegin::Blocked;
        }
        if capture.bytes.len() > MAX_SELECTED_FILE_BYTES {
            return BoundSaveBegin::TooLarge;
        }
        let Some(snapshot) = self.workspace.snapshot(capture.open) else {
            return BoundSaveBegin::TargetMismatch;
        };
        if snapshot.format != WriterFormat::Tex {
            return BoundSaveBegin::TargetMismatch;
        }
        if snapshot.reconciling {
            return BoundSaveBegin::Refused(Refusal::Reconciling(capture.open));
        }
        if self.workspace.active() != ActiveView::Document(capture.open)
            || snapshot.target.as_ref() != Some(&capture.target_id)
            || snapshot.revision != capture.revision
            || snapshot.owner != capture.owner
        {
            return BoundSaveBegin::TargetMismatch;
        }
        if snapshot.input_pending {
            return BoundSaveBegin::Refused(Refusal::InputPending(capture.open));
        }
        let Some(tab) = self.tex_tabs.get(&capture.open) else {
            return BoundSaveBegin::TargetMismatch;
        };
        if tab.pending.is_some() {
            return BoundSaveBegin::Refused(Refusal::InputPending(capture.open));
        }
        let Some(bound) = tab.bound_target.as_ref() else {
            return BoundSaveBegin::TargetMismatch;
        };
        if bound.target_id != capture.target_id {
            return BoundSaveBegin::TargetMismatch;
        }
        if bound.baseline.is_none() {
            return BoundSaveBegin::NoBaseline;
        }
        if bound.baseline.as_ref() != Some(&capture.baseline) {
            return BoundSaveBegin::TargetMismatch;
        }
        match self.workspace.begin_save(capture.open) {
            Ok(ticket) => {
                if ticket.owner != capture.owner
                    || ticket.revision != capture.revision
                    || ticket.target != capture.target_id
                {
                    let _ = self.workspace.complete_save(ticket, SaveOutcome::Failed);
                    BoundSaveBegin::TargetMismatch
                } else {
                    BoundSaveBegin::Started(ticket)
                }
            }
            Err(refusal) => BoundSaveBegin::Refused(refusal),
        }
    }

    /// The ticket's owner is the authority for context ownership; BoundSaveContext
    /// intentionally carries no owner field. Revision is intentionally ignored
    /// so edits made while the worker runs remain a StillDirty success.
    pub(crate) fn tex_bound_target_matches(
        &self,
        ticket: &SaveTicket,
        expected_baseline: &CreatedFileBaseline,
    ) -> bool {
        self.workspace
            .snapshot(ticket.open)
            .is_some_and(|snapshot| {
                snapshot.open == ticket.open
                    && snapshot.format == WriterFormat::Tex
                    && snapshot.target.as_ref() == Some(&ticket.target)
                    && snapshot.owner == ticket.owner
                    && !snapshot.reconciling
            })
            && self
                .tex_tabs
                .get(&ticket.open)
                .and_then(|tab| tab.bound_target.as_ref())
                .is_some_and(|bound| {
                    bound.target_id == ticket.target
                        && bound.baseline.as_ref() == Some(expected_baseline)
                })
    }

    /// Settle a bound TeX replacement. A new baseline is adopted only after
    /// docs accepted a Clean/StillDirty save for the same target and owner;
    /// Unknown/failure/cancellation/stale leave the previous baseline intact.
    pub(crate) fn complete_tex_bound_save(
        &mut self,
        ticket: SaveTicket,
        outcome: SaveOutcome,
        expected_baseline: &CreatedFileBaseline,
        new_baseline: Option<CreatedFileBaseline>,
    ) -> SaveCompletion {
        let open = ticket.open;
        let target_id = ticket.target.clone();
        let owner = ticket.owner;
        let completion = self.workspace.complete_save(ticket, outcome);
        if matches!(
            completion.result,
            SaveResult::Clean | SaveResult::StillDirty
        ) && let Some(new_baseline) = new_baseline
            && self.workspace.snapshot(open).is_some_and(|snapshot| {
                snapshot.format == WriterFormat::Tex
                    && snapshot.target.as_ref() == Some(&target_id)
                    && snapshot.owner == owner
            })
            && let Some(tab) = self.tex_tabs.get_mut(&open)
            && let Some(bound) = tab.bound_target.as_mut()
            && bound.target_id == target_id
            && bound.baseline.as_ref() == Some(expected_baseline)
        {
            bound.baseline = Some(new_baseline);
        }
        completion
    }
}
