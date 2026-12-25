//! Frozen copy IDs, pure mapping helpers and state types for create-only Save.

use nekooffice_docs::{SaveResult, SaveTargetId};
use nekooffice_localization::MessageId;
use nekooffice_platform::{
    MAX_SELECTED_FILE_BYTES, SelectedFileTarget, SelectedFileTargetError, SelectedFileWriteOutcome,
    SelectedFileWriteRequestError,
};
use nsh_core::file_dialog::{FileFilter, SaveDialog};

use super::super::NoteKind;
use crate::note::CapturedSave;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SavePhase {
    Idle,
    DialogPending,
    WorkerRunning,
    Result,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SaveContext {
    pub(crate) ticket: u64,
    pub(crate) display: u64,
    pub(crate) captured: CapturedSave,
    /// The selected target clone retained until docs binds it on Saved/Unknown.
    pub(crate) target: Option<SelectedFileTarget>,
    /// A blocked close request arrived while the native dialog was open: the
    /// late dialog answer must fail as STATE_CHANGED without minting a ticket
    /// or writing a file.
    pub(crate) invalidated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveFeedback {
    Status(MessageId),
    Error(MessageId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveDisabledReason {
    Prompt,
    OpenPending,
    CopyPending,
    SavePending,
    RestorePending,
    LeaseBusy,
    Trash,
    Reconciling,
    InputPending,
    BoundClean,
    NoBaseline,
}

impl SaveDisabledReason {
    pub(crate) const fn message(self) -> MessageId {
        match self {
            Self::Prompt => MessageId::NoteSaveReasonPrompt,
            Self::OpenPending => MessageId::NoteSaveReasonOpenPending,
            Self::CopyPending => MessageId::NoteSaveReasonCopyPending,
            Self::SavePending => MessageId::NoteSaveReasonSavePending,
            Self::RestorePending => MessageId::NoteSaveReasonRestorePending,
            Self::LeaseBusy => MessageId::NoteSaveReasonLeaseBusy,
            Self::Trash => MessageId::TrashBusy,
            Self::Reconciling => MessageId::NoteSaveReasonReconciling,
            Self::InputPending => MessageId::NoteInputPending,
            Self::BoundClean => MessageId::NoteSaveReasonClean,
            Self::NoBaseline => MessageId::NoteSaveNoBaseline,
        }
    }
}

pub(crate) const BOUND_SAVE_LABEL: MessageId = MessageId::NoteCommandSave;
pub(crate) const BOUND_SAVE_NO_BASELINE: MessageId = MessageId::NoteSaveNoBaseline;
#[cfg(test)]
pub(crate) const SAVE_STATE_CHANGED_TEXT: MessageId = MessageId::NoteSaveStateChanged;

pub(crate) fn save_file_dialog(kind: NoteKind) -> SaveDialog {
    let file_name = match kind {
        NoteKind::Md => "Untitled.md",
        NoteKind::Mdx => "Untitled.mdx",
    };
    SaveDialog::new()
        .title("Save")
        .button_label("Save")
        .file_name(file_name)
        .filter(FileFilter::new("Markdown", ["md", "mdx"]))
}

pub(crate) fn first_save_target_id(ticket: u64) -> SaveTargetId {
    SaveTargetId::new(format!("first-save:{ticket}"))
}

pub(crate) fn save_target_error(error: SelectedFileTargetError) -> MessageId {
    match error {
        SelectedFileTargetError::UnsupportedExtension => MessageId::NoteCopyExtension,
        _ => MessageId::NoteCopyPathInvalid,
    }
}

pub(crate) fn save_extension_matches(kind: NoteKind, target: &SelectedFileTarget) -> bool {
    let leaf = target.leaf_str();
    let Some((_, extension)) = leaf.rsplit_once('.') else {
        return false;
    };
    match kind {
        NoteKind::Md => extension.eq_ignore_ascii_case("md"),
        NoteKind::Mdx => extension.eq_ignore_ascii_case("mdx"),
    }
}

pub(crate) fn save_request_error(error: SelectedFileWriteRequestError) -> MessageId {
    match error {
        SelectedFileWriteRequestError::BytesTooLong => MessageId::NoteSaveTooLarge,
        SelectedFileWriteRequestError::ZeroAttempt => MessageId::NoteSaveStateChanged,
    }
}

pub(crate) fn save_bytes_within_limit(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_SELECTED_FILE_BYTES
}

pub(crate) fn save_outcome_error(outcome: SelectedFileWriteOutcome) -> MessageId {
    match outcome {
        SelectedFileWriteOutcome::Created => MessageId::NoteSaveUnknown,
        SelectedFileWriteOutcome::Cancelled => MessageId::NoteSaveCancelledPrePublish,
        SelectedFileWriteOutcome::TargetExists => MessageId::NoteCopyTargetExists,
        SelectedFileWriteOutcome::TargetConflict => MessageId::NoteCopyTargetConflict,
        SelectedFileWriteOutcome::Failed => MessageId::NoteSaveNotPublished,
        SelectedFileWriteOutcome::Unconfirmed => MessageId::NoteSaveUnknown,
        SelectedFileWriteOutcome::ParentMissing => MessageId::NoteCopyParentMissing,
        SelectedFileWriteOutcome::ParentNotDirectory => MessageId::NoteCopyParentNotDirectory,
        SelectedFileWriteOutcome::UnsafePath => MessageId::NoteCopySymlink,
        SelectedFileWriteOutcome::PermissionDenied => MessageId::NoteCopyPermission,
        SelectedFileWriteOutcome::Unsupported => MessageId::NoteCopyUnsupported,
        SelectedFileWriteOutcome::Unavailable => MessageId::NoteSaveOsError,
    }
}

/// Map the settled docs result and (when a worker ran) its port outcome to
/// the exact save feedback. Stale always fails closed, never reporting success
/// or claiming nothing was created.
pub(crate) fn save_worker_feedback(
    result: SaveResult,
    outcome: Option<SelectedFileWriteOutcome>,
    panicked: bool,
) -> SaveFeedback {
    match result {
        SaveResult::Clean => SaveFeedback::Status(MessageId::NoteSaveSaved),
        SaveResult::StillDirty => SaveFeedback::Status(MessageId::NoteSaveStillDirty),
        SaveResult::Cancelled => SaveFeedback::Error(MessageId::NoteSaveCancelledPrePublish),
        SaveResult::Failed => {
            SaveFeedback::Error(outcome.map_or(MessageId::NoteSaveNotPublished, save_outcome_error))
        }
        SaveResult::Unknown => SaveFeedback::Error(if panicked {
            MessageId::NoteSaveWorkerPanic
        } else {
            MessageId::NoteSaveUnknown
        }),
        SaveResult::Stale => SaveFeedback::Error(MessageId::NoteSaveStaleResult),
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
