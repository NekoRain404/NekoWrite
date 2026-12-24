//! Pure copy, selection and availability policy for save history.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use nekooffice_docs::OpenId;
use nekooffice_platform::save_history::{HistoryDocumentKey, HistoryVersionId};
use nekooffice_platform::{CreatedFileBaseline, SelectedFileTarget};

use super::NoteKind;

pub(crate) const SAVE_HISTORY_LABEL: &str = "Save history…";
pub(crate) const HISTORY_PANEL_TITLE: &str = "Save history";
pub(crate) const HISTORY_PANEL_DESCRIPTION: &str = "Versions saved before this file was overwritten. Restoring creates a new copy; it does not change the current file or this tab.";
pub(crate) const HISTORY_EMPTY_TEXT: &str = "No saved versions for this file yet.";
pub(crate) const HISTORY_LOADING_TEXT: &str = "Loading save history…";
pub(crate) const HISTORY_UNAVAILABLE_TEXT: &str =
    "Save history is unavailable for the current data folder. No file was changed.";
pub(crate) const HISTORY_LOAD_FAILED_TEXT: &str = "Save history could not be loaded. Try again.";
pub(crate) const HISTORY_EARLIER_NOTICE: &str = "Earlier path history — confirm before restoring";
pub(crate) const HISTORY_CONFIRM_TEXT: &str =
    "These versions may belong to another file at this path. Restore as copy anyway…";
pub(crate) const HISTORY_UNRECONCILED_LABEL: &str = "Unreconciled — kept for safety";
pub(crate) const HISTORY_PROTECTED_LABEL: &str = "Protected";
pub(crate) const HISTORY_RESTORE_LABEL: &str = "Restore as copy…";
pub(crate) const HISTORY_CLOSE_LABEL: &str = "Close";
pub(crate) const HISTORY_CONFIRM_ACTION: &str = "Restore as copy anyway…";
pub(crate) const HISTORY_RETRY_LABEL: &str = "Retry";
pub(crate) const HISTORY_RESTORING_TEXT: &str = "Restoring history version…";

pub(crate) const RESTORE_SUCCESS: &str =
    "History version restored as a new copy and opened in a new tab.";
pub(crate) const RESTORE_TARGET_EXISTS: &str =
    "A file already exists at that location. Choose a new name; nothing was overwritten.";
pub(crate) const RESTORE_EXPIRED: &str =
    "This history version is no longer available; reopen Save history.";
pub(crate) const RESTORE_INTEGRITY: &str =
    "This history version failed its integrity check and was not restored.";
pub(crate) const RESTORE_CANCELLED: &str = "Restore cancelled; no copy was created.";
pub(crate) const RESTORE_STALE_SELECTION: &str =
    "The selected history version or document changed; no copy was created.";
pub(crate) const RESTORE_CREATE_FAILED: &str =
    "The copy could not be created. The current file and tab were not changed.";
pub(crate) const RESTORE_TOO_LARGE: &str =
    "This history version is larger than the current 8 MB copy limit and was not restored.";
pub(crate) const RESTORE_DIALOG_FAILED: &str =
    "The restore dialog is unavailable; no copy was created.";
pub(crate) const RESTORE_EXTENSION_TEXT: &str =
    "The selected file name must end in .md or .mdx; no copy was created.";
pub(crate) const RESTORE_PATH_INVALID: &str =
    "The selected path cannot be used as a new file; no copy was created.";
pub(crate) const RESTORE_BINDING_CHANGED: &str =
    "The selected history version or document changed; no copy was created.";
pub(crate) const RESTORE_READBACK_MISMATCH: &str = "The copy was created at the selected location, but its contents did not match the selected history version; it was not opened. The copy was kept.";
pub(crate) const RESTORE_READBACK_UNVERIFIED: &str = "The copy was created at the selected location, but it could not be verified; it was not opened. The copy was kept.";
pub(crate) const RESTORE_OPEN_FAILED: &str = "The copy was created at the selected location, but it could not be opened in a new tab. The copy was kept. The current file and tab were not changed.";
pub(crate) const RESTORE_BUSY: &str =
    "Another file operation is still finishing; no copy was created.";
pub(crate) const RESTORE_CLOSE_BLOCKED: &str =
    "Close cannot complete while a history restore is in progress; wait for it to finish.";

pub(crate) const HISTORY_REASON_PROMPT: &str =
    "Save history is unavailable while a close prompt is open.";
pub(crate) const HISTORY_REASON_SAVE_PENDING: &str =
    "Save history is unavailable while a save is in progress.";
pub(crate) const HISTORY_REASON_OPEN_PENDING: &str =
    "Save history is unavailable while a file selection is in progress.";
pub(crate) const HISTORY_REASON_COPY_PENDING: &str =
    "Save history is unavailable while another file operation is in progress.";
pub(crate) const HISTORY_REASON_RESTORE_PENDING: &str =
    "Save history is unavailable while a restore is in progress.";
pub(crate) const HISTORY_REASON_LOADING: &str = "Save history is already loading.";
pub(crate) const HISTORY_REASON_LEASE_BUSY: &str =
    "Another file operation is still finishing; try again after it returns.";
pub(crate) const HISTORY_REASON_IME: &str =
    "Finish (Enter) or cancel (Esc) the input method composition first.";
pub(crate) const HISTORY_REASON_RENAME: &str = "Save history is unavailable while renaming a tab.";
pub(crate) const HISTORY_REASON_OVERLAY: &str =
    "Close the search or command palette before opening save history.";
pub(crate) const HISTORY_REASON_PAGE: &str = "Save history is unavailable outside a document.";
pub(crate) const HISTORY_REASON_NO_BINDING: &str =
    "Save history is unavailable until this document has a bound saved file.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HistorySelection {
    pub(crate) document_key: HistoryDocumentKey,
    pub(crate) version_id: HistoryVersionId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HistorySourceBinding {
    pub(crate) open: OpenId,
    pub(crate) kind: NoteKind,
    pub(crate) target: SelectedFileTarget,
    pub(crate) baseline: CreatedFileBaseline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HistoryLoadPhase {
    Idle,
    Loading,
    Ready,
    Unavailable,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RestoreWorkerOutcome {
    CreatedVerified {
        target: SelectedFileTarget,
        baseline: CreatedFileBaseline,
        bytes: Vec<u8>,
        content_fingerprint: String,
    },
    CreatedMismatch,
    CreatedUnverified,
    NotStarted {
        expired: bool,
        integrity: bool,
        too_large: bool,
        stale: bool,
        failed: bool,
    },
    NotCreated {
        target_exists: bool,
        cancelled: bool,
        failed: bool,
    },
}

#[derive(Default)]
pub(crate) struct HistoryDocumentGates {
    active: Mutex<HashSet<String>>,
}

pub(crate) struct HistoryDocumentGate {
    owner: Arc<HistoryDocumentGates>,
    key: String,
}

impl HistoryDocumentGates {
    pub(crate) fn try_acquire(self: &Arc<Self>, key: &str) -> Option<HistoryDocumentGate> {
        let mut active = self.active.lock().ok()?;
        if !active.insert(key.to_owned()) {
            return None;
        }
        Some(HistoryDocumentGate {
            owner: Arc::clone(self),
            key: key.to_owned(),
        })
    }
}

impl Drop for HistoryDocumentGate {
    fn drop(&mut self) {
        if let Ok(mut active) = self.owner.active.lock() {
            active.remove(&self.key);
        }
    }
}

pub(crate) fn restore_button_label(requires_confirmation: bool, confirmed: bool) -> &'static str {
    if requires_confirmation && confirmed {
        HISTORY_CONFIRM_ACTION
    } else {
        HISTORY_RESTORE_LABEL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_document_gate_returns_busy_for_same_key_and_allows_other_key() {
        let gates = Arc::new(HistoryDocumentGates::default());
        let held = gates.try_acquire("doc-a").expect("first gate");
        assert!(gates.try_acquire("doc-a").is_none());
        let other = gates.try_acquire("doc-b").expect("other doc");
        drop(held);
        assert!(gates.try_acquire("doc-a").is_some());
        drop(other);
    }
}
