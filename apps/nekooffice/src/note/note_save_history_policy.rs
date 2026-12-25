//! Pure copy, selection and availability policy for save history.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use nekooffice_docs::OpenId;
use nekooffice_localization::MessageId;
use nekooffice_platform::save_history::{HistoryDocumentKey, HistoryVersionId};
use nekooffice_platform::{CreatedFileBaseline, SelectedFileTarget};

use super::NoteKind;

pub(crate) const SAVE_HISTORY_LABEL: MessageId = MessageId::NoteSaveHistoryAction;
pub(crate) const HISTORY_PANEL_TITLE: MessageId = MessageId::NoteSaveHistoryTitle;
pub(crate) const HISTORY_PANEL_DESCRIPTION: MessageId = MessageId::NoteSaveHistoryDescription;
pub(crate) const HISTORY_EMPTY_TEXT: MessageId = MessageId::NoteSaveHistoryEmpty;
pub(crate) const HISTORY_LOADING_TEXT: MessageId = MessageId::NoteSaveHistoryLoading;
pub(crate) const HISTORY_UNAVAILABLE_TEXT: MessageId = MessageId::NoteSaveHistoryUnavailable;
pub(crate) const HISTORY_LOAD_FAILED_TEXT: MessageId = MessageId::NoteSaveHistoryLoadFailed;
pub(crate) const HISTORY_EARLIER_NOTICE: MessageId = MessageId::NoteSaveHistoryEarlierPath;
pub(crate) const HISTORY_CONFIRM_TEXT: MessageId = MessageId::NoteSaveHistoryConfirm;
pub(crate) const HISTORY_UNRECONCILED_LABEL: MessageId = MessageId::NoteSaveHistoryUnreconciled;
pub(crate) const HISTORY_PROTECTED_LABEL: MessageId = MessageId::NoteSaveHistoryProtected;
pub(crate) const HISTORY_RESTORE_LABEL: MessageId = MessageId::NoteSaveHistoryRestore;
pub(crate) const HISTORY_CLOSE_LABEL: MessageId = MessageId::Close;
pub(crate) const HISTORY_CONFIRM_ACTION: MessageId = MessageId::NoteSaveHistoryRestoreConfirm;
pub(crate) const HISTORY_RETRY_LABEL: MessageId = MessageId::NoteSaveHistoryRetry;
pub(crate) const HISTORY_RESTORING_TEXT: MessageId = MessageId::NoteSaveHistoryRestoring;
pub(crate) const HISTORY_TICKET_EXHAUSTED: MessageId = MessageId::NoteSaveHistoryTicketExhausted;

pub(crate) const RESTORE_SUCCESS: &str =
    "History version restored as a new copy and opened in a new tab.";
pub(crate) const RESTORE_TARGET_EXISTS: MessageId = MessageId::NoteSaveHistoryRestoreTargetExists;
pub(crate) const RESTORE_EXPIRED: MessageId = MessageId::NoteSaveHistoryRestoreExpired;
pub(crate) const RESTORE_INTEGRITY: MessageId = MessageId::NoteSaveHistoryRestoreIntegrity;
pub(crate) const RESTORE_CANCELLED: MessageId = MessageId::NoteSaveHistoryRestoreCancelled;
pub(crate) const RESTORE_STALE_SELECTION: MessageId = MessageId::NoteSaveHistoryRestoreStale;
pub(crate) const RESTORE_CREATE_FAILED: MessageId = MessageId::NoteSaveHistoryRestoreCreateFailed;
pub(crate) const RESTORE_TOO_LARGE: MessageId = MessageId::NoteSaveHistoryRestoreTooLarge;
pub(crate) const RESTORE_DIALOG_FAILED: MessageId = MessageId::NoteSaveHistoryRestoreDialogFailed;
pub(crate) const RESTORE_EXTENSION_TEXT: MessageId = MessageId::NoteSaveHistoryRestoreExtension;
pub(crate) const RESTORE_PATH_INVALID: MessageId = MessageId::NoteSaveHistoryRestorePathInvalid;
pub(crate) const RESTORE_READBACK_MISMATCH: MessageId =
    MessageId::NoteSaveHistoryRestoreReadbackMismatch;
pub(crate) const RESTORE_READBACK_UNVERIFIED: MessageId =
    MessageId::NoteSaveHistoryRestoreReadbackUnverified;
pub(crate) const RESTORE_OPEN_FAILED: MessageId = MessageId::NoteSaveHistoryRestoreOpenFailed;
pub(crate) const RESTORE_BUSY: MessageId = MessageId::NoteSaveHistoryRestoreBusy;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HistoryUnavailableReason {
    Prompt,
    SavePending,
    OpenPending,
    CopyPending,
    RestorePending,
    Loading,
    LeaseBusy,
    InputPending,
    Rename,
    Overlay,
    Page,
    NoBinding,
}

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

pub(crate) fn restore_button_label(requires_confirmation: bool, confirmed: bool) -> MessageId {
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
