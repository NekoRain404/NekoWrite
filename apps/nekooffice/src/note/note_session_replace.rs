//! Bound-target replacement capture, docs ticket and baseline updates.
//!
//! Capture freezes target/baseline/revision/bytes before minting the docs
//! save ticket. During the worker edits may continue; only a matching Saved
//! completion records the new baseline for the captured target.

use std::fmt;

use nekooffice_docs::{
    ActiveView, OpenId, OwnerGeneration, Refusal, Revision, SaveCompletion, SaveOutcome,
    SaveResult, SaveTargetId, SaveTicket,
};
use nekooffice_platform::{CreatedFileBaseline, MAX_SELECTED_FILE_BYTES, SelectedFileTarget};

use super::note_session::NoteSession;

/// Immutable bound-target bytes and identity captured when replacement starts.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct BoundSaveCapture {
    pub(crate) open: OpenId,
    pub(crate) target_id: SaveTargetId,
    pub(crate) target: SelectedFileTarget,
    pub(crate) baseline: CreatedFileBaseline,
    pub(crate) revision: Revision,
    pub(crate) owner: OwnerGeneration,
    pub(crate) bytes: Vec<u8>,
}

impl fmt::Debug for BoundSaveCapture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BoundSaveCapture")
            .field("open", &self.open)
            .field("target_len", &self.target.as_os_str().len())
            .field("baseline", &self.baseline)
            .field("revision", &self.revision)
            .field("owner", &self.owner.get())
            .field("bytes_len", &self.bytes.len())
            .finish()
    }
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
    TooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BoundSaveBegin {
    Started(SaveTicket),
    TargetMismatch,
    NoBaseline,
    TooLarge,
    Blocked,
    Refused(Refusal),
}

impl NoteSession {
    /// Capture the active bound tab's stored target, verified baseline and
    /// immutable assembled bytes; mismatch or missing baseline fails closed.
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
        let assembled = tab.source.assembled();
        if assembled.len() > MAX_SELECTED_FILE_BYTES {
            return Err(BoundSaveCaptureError::TooLarge);
        }
        Ok(BoundSaveCapture {
            open,
            target_id: target_id.clone(),
            target: bound.target.clone(),
            baseline,
            revision: snapshot.revision,
            owner: snapshot.owner,
            bytes: assembled.into_bytes(),
        })
    }

    /// Recheck the captured revision/target/baseline against docs and mint the
    /// bound-save ticket; failure never allocates a worker or touches disk.
    pub(crate) fn begin_bound_save(&mut self, capture: &BoundSaveCapture) -> BoundSaveBegin {
        if self.prompt.is_some() {
            return BoundSaveBegin::Blocked;
        }
        if capture.bytes.len() > MAX_SELECTED_FILE_BYTES {
            return BoundSaveBegin::TooLarge;
        }
        let Some(snapshot) = self.workspace.snapshot(capture.open) else {
            return BoundSaveBegin::TargetMismatch;
        };
        if self.workspace.active() != ActiveView::Document(capture.open)
            || snapshot.target.as_ref() != Some(&capture.target_id)
            || snapshot.reconciling
            || snapshot.input_pending
            || snapshot.revision != capture.revision
            || snapshot.owner != capture.owner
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
        if bound.baseline.as_ref() != Some(&capture.baseline) {
            return BoundSaveBegin::Blocked;
        }
        match self.workspace.begin_save(capture.open) {
            Ok(ticket) => {
                if ticket.owner != capture.owner
                    || ticket.revision != capture.revision
                    || ticket.target != capture.target_id
                {
                    let _ = self.workspace.complete_save(ticket, SaveOutcome::Failed);
                    BoundSaveBegin::Blocked
                } else {
                    BoundSaveBegin::Started(ticket)
                }
            }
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

    /// Settle a bound replacement. A new readback baseline is recorded only
    /// for a Clean/StillDirty success whose captured target/baseline still
    /// matches the tab; Unknown locks, Stale and failures leave it untouched.
    pub(crate) fn complete_bound_replace(
        &mut self,
        ticket: SaveTicket,
        outcome: SaveOutcome,
        expected_baseline: &CreatedFileBaseline,
        new_baseline: Option<CreatedFileBaseline>,
    ) -> SaveCompletion {
        let open = ticket.open;
        let target_id = ticket.target.clone();
        let completion = self.workspace.complete_save(ticket, outcome);
        if matches!(
            completion.result,
            SaveResult::Clean | SaveResult::StillDirty
        ) && let Some(new_baseline) = new_baseline
            && self
                .workspace
                .snapshot(open)
                .and_then(|snapshot| snapshot.target)
                .as_ref()
                == Some(&target_id)
            && let Some(tab) = self.tabs.get_mut(&open)
            && let Some(bound) = tab.bound_target.as_mut()
            && bound.target_id == target_id
            && bound.baseline.as_ref() == Some(expected_baseline)
        {
            bound.baseline = Some(new_baseline);
        }
        completion
    }
}
