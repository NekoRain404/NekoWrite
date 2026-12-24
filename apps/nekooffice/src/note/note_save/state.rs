//! Frozen copy, pure mapping helpers and state types for create-only Save.

use nekooffice_docs::{SaveOutcome, SaveResult, SaveTargetId};
use nekooffice_platform::{
    ExistingFileCheckOutcome, MAX_SELECTED_FILE_BYTES, SelectedFileTarget, SelectedFileTargetError,
    SelectedFileWriteOutcome, SelectedFileWriteRequestError,
};
use nsh_core::file_dialog::{FileFilter, SaveDialog};

use super::super::NoteKind;
use crate::note::CapturedSave;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SavePhase {
    Idle,
    DialogPending,
    WorkerRunning,
    Checking,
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
    Status(&'static str),
    Error(&'static str),
}

pub(crate) const SAVE_PENDING_TEXT: &str = "Waiting for a save location…";
pub(crate) const SAVE_RUNNING_TEXT: &str = "Saving…";
pub(crate) const CHECKING_TEXT: &str = "Checking…";

pub(crate) const SAVE_REASON_PROMPT: &str = "Save is unavailable while a close prompt is open.";
pub(crate) const SAVE_REASON_OPEN_PENDING: &str =
    "Save is unavailable while a file selection is in progress.";
pub(crate) const SAVE_REASON_COPY_PENDING: &str =
    "Save is unavailable while another file operation is in progress.";
pub(crate) const SAVE_REASON_SAVE_PENDING: &str = "A save is already in progress.";
pub(crate) const SAVE_REASON_LEASE_BUSY: &str =
    "Another file operation is still finishing; try again after it returns.";
pub(crate) const SAVE_REASON_RECONCILING: &str =
    "Saving is blocked because a previous save result could not be confirmed.";
pub(crate) const SAVE_REASON_BOUND_CLEAN: &str = "No unsaved changes.";
pub(crate) const BOUND_SAVE_LABEL: &str = "Save";
pub(crate) const BOUND_SAVE_NO_BASELINE: &str = "This file cannot be saved because its verified creation baseline is unavailable. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_UNSAFE_REPLACE: &str = "This version cannot safely overwrite an existing file; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_CHANGED: &str = "The file changed on disk since it was first saved; nothing was overwritten. Use Save a copy to keep your version.";
pub(crate) const BOUND_SAVE_MISSING: &str = "The saved file no longer exists; nothing was overwritten. Use Save a copy to create a new file.";
pub(crate) const BOUND_SAVE_UNSAFE: &str = "The saved path is no longer a safe single-link regular file; it was not read or overwritten. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_PARENT_MISSING: &str = "The saved file's folder no longer exists; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_PARENT_NOT_DIRECTORY: &str = "The saved file's parent is not a directory; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_UNSAFE_PATH: &str = "The saved path contains a symlink; it was not followed and nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_PERMISSION: &str = "The saved file could not be checked: permission denied; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_UNSUPPORTED: &str = "Checking this file safely is not supported here; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_OS_ERROR: &str = "The saved file could not be checked because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_CANCELLED: &str =
    "Checking the saved file was cancelled; nothing was overwritten.";
pub(crate) const BOUND_SAVE_WORKER_PANIC: &str = "The check worker stopped unexpectedly; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const BOUND_SAVE_BUSY: &str =
    "Another file operation is still finishing; nothing was overwritten.";
pub(crate) const BOUND_SAVE_START_FAILED: &str =
    "The file check could not be started; nothing was overwritten.";
pub(crate) const BOUND_SAVE_STALE_RESULT: &str =
    "The check result could not be applied because the tab state changed; nothing was overwritten.";

pub(crate) const SAVED_STATUS: &str = "Saved to the selected file.";
pub(crate) const STILL_DIRTY_STATUS: &str =
    "Saved the captured version; newer edits are still unsaved.";
pub(crate) const SAVE_DIALOG_CANCELLED_TEXT: &str = "Save cancelled; no file was written.";
pub(crate) const SAVE_DIALOG_FAILED_TEXT: &str =
    "The save dialog is unavailable; no file was written.";
pub(crate) const SAVE_PATH_INVALID_TEXT: &str =
    "The selected path cannot be used as a new file; no file was written.";
pub(crate) const SAVE_EXTENSION_TEXT: &str =
    "The selected file name must end in .md or .mdx; no file was written.";
pub(crate) const SAVE_FORMAT_MISMATCH_TEXT: &str =
    "The selected file name does not match this document's format; no file was written.";
pub(crate) const SAVE_TOO_LARGE_TEXT: &str =
    "The note is larger than the 8 MiB save limit; no file was written.";
pub(crate) const SAVE_TARGET_EXISTS_TEXT: &str =
    "The selected file already exists; nothing was overwritten.";
pub(crate) const SAVE_TARGET_CONFLICT_TEXT: &str =
    "The selected path could not be safely used as a new file; nothing was overwritten or written.";
pub(crate) const SAVE_PARENT_MISSING_TEXT: &str =
    "The selected file's folder no longer exists; no file was written.";
pub(crate) const SAVE_PARENT_NOT_DIRECTORY_TEXT: &str =
    "The selected file's parent is not a directory; no file was written.";
pub(crate) const SAVE_SYMLINK_TEXT: &str = "The selected path is a symlink or contains a symlink; it was not followed and no file was written.";
pub(crate) const SAVE_PERMISSION_TEXT: &str =
    "The selected folder could not be written: permission denied; no file was written.";
pub(crate) const SAVE_UNSUPPORTED_TEXT: &str = "The required safe create-only open is not supported here; no fallback was attempted and no file was written.";
pub(crate) const SAVE_OS_ERROR_TEXT: &str =
    "The file could not be saved because of an operating-system error; no file was created.";
pub(crate) const SAVE_CANCELLED_PREPUBLISH_TEXT: &str =
    "Saving was cancelled before the file was created; no file was written.";
pub(crate) const SAVE_NOT_PUBLISHED_TEXT: &str =
    "The file could not be saved; no file was created.";
pub(crate) const SAVE_STATE_CHANGED_TEXT: &str =
    "The save was not started because the tab or window changed; no file was written.";
pub(crate) const SAVE_BUSY_TEXT: &str =
    "Another file operation is still finishing; no file was written.";
pub(crate) const SAVE_TICKET_EXHAUSTED_TEXT: &str =
    "Could not start saving because the in-memory ticket is exhausted; no file was written.";
pub(crate) const SAVE_START_FAILED_TEXT: &str =
    "The save could not be started; no file was written.";
pub(crate) const SAVE_UNKNOWN_TEXT: &str = "The save could not be confirmed; the selected file may or may not have been created. Saving and closing are blocked because the result is unknown.";
pub(crate) const SAVE_WORKER_PANIC_TEXT: &str = "The save worker stopped unexpectedly. The file may or may not have been created; saving and closing are blocked because the result is unknown.";
pub(crate) const SAVE_STALE_RESULT_TEXT: &str = "The save result could not be applied because the tab state changed; the file may or may not have been created. Check it before retrying.";

pub(crate) const CLOSE_SAVE_PENDING: &str =
    "Close cannot complete while a save is in progress; wait for the save to finish.";
pub(crate) const CLOSE_SAVE_RECONCILING: &str = "Close cannot complete because a previous save result could not be confirmed; nothing was discarded.";
pub(crate) const CLOSE_SAVE_TARGETLESS_REASON: &str =
    "Saving from the close prompt is not connected yet; cancel and use Save, or use Save a copy.";
pub(crate) const CLOSE_SAVE_BOUND_REASON: &str =
    "Saving changes to an existing file is not available from the close prompt; use Save a copy.";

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

pub(crate) fn save_target_error(error: SelectedFileTargetError) -> &'static str {
    match error {
        SelectedFileTargetError::UnsupportedExtension => SAVE_EXTENSION_TEXT,
        _ => SAVE_PATH_INVALID_TEXT,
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

pub(crate) fn save_request_error(error: SelectedFileWriteRequestError) -> &'static str {
    match error {
        SelectedFileWriteRequestError::BytesTooLong => SAVE_TOO_LARGE_TEXT,
        SelectedFileWriteRequestError::ZeroAttempt => SAVE_STATE_CHANGED_TEXT,
    }
}

pub(crate) fn save_bytes_within_limit(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_SELECTED_FILE_BYTES
}

pub(crate) fn save_outcome_error(outcome: SelectedFileWriteOutcome) -> &'static str {
    match outcome {
        SelectedFileWriteOutcome::Created => SAVE_UNKNOWN_TEXT,
        SelectedFileWriteOutcome::Cancelled => SAVE_CANCELLED_PREPUBLISH_TEXT,
        SelectedFileWriteOutcome::TargetExists => SAVE_TARGET_EXISTS_TEXT,
        SelectedFileWriteOutcome::TargetConflict => SAVE_TARGET_CONFLICT_TEXT,
        SelectedFileWriteOutcome::Failed => SAVE_NOT_PUBLISHED_TEXT,
        SelectedFileWriteOutcome::Unconfirmed => SAVE_UNKNOWN_TEXT,
        SelectedFileWriteOutcome::ParentMissing => SAVE_PARENT_MISSING_TEXT,
        SelectedFileWriteOutcome::ParentNotDirectory => SAVE_PARENT_NOT_DIRECTORY_TEXT,
        SelectedFileWriteOutcome::UnsafePath => SAVE_SYMLINK_TEXT,
        SelectedFileWriteOutcome::PermissionDenied => SAVE_PERMISSION_TEXT,
        SelectedFileWriteOutcome::Unsupported => SAVE_UNSUPPORTED_TEXT,
        SelectedFileWriteOutcome::Unavailable => SAVE_OS_ERROR_TEXT,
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
        SaveResult::Clean => SaveFeedback::Status(SAVED_STATUS),
        SaveResult::StillDirty => SaveFeedback::Status(STILL_DIRTY_STATUS),
        SaveResult::Cancelled => SaveFeedback::Error(SAVE_CANCELLED_PREPUBLISH_TEXT),
        SaveResult::Failed => {
            SaveFeedback::Error(outcome.map_or(SAVE_NOT_PUBLISHED_TEXT, save_outcome_error))
        }
        SaveResult::Unknown => SaveFeedback::Error(if panicked {
            SAVE_WORKER_PANIC_TEXT
        } else {
            SAVE_UNKNOWN_TEXT
        }),
        SaveResult::Stale => SaveFeedback::Error(SAVE_STALE_RESULT_TEXT),
    }
}

pub(crate) fn bound_docs_outcome(outcome: ExistingFileCheckOutcome) -> SaveOutcome {
    match outcome {
        ExistingFileCheckOutcome::Cancelled => SaveOutcome::Cancelled,
        ExistingFileCheckOutcome::MatchesBaseline
        | ExistingFileCheckOutcome::Changed
        | ExistingFileCheckOutcome::Missing
        | ExistingFileCheckOutcome::Unsafe
        | ExistingFileCheckOutcome::ParentMissing
        | ExistingFileCheckOutcome::ParentNotDirectory
        | ExistingFileCheckOutcome::UnsafePath
        | ExistingFileCheckOutcome::PermissionDenied
        | ExistingFileCheckOutcome::Unsupported
        | ExistingFileCheckOutcome::Unavailable
        | ExistingFileCheckOutcome::Failed => SaveOutcome::Failed,
    }
}

pub(crate) fn bound_outcome_error(outcome: ExistingFileCheckOutcome) -> &'static str {
    match outcome {
        ExistingFileCheckOutcome::MatchesBaseline => BOUND_SAVE_UNSAFE_REPLACE,
        ExistingFileCheckOutcome::Changed => BOUND_SAVE_CHANGED,
        ExistingFileCheckOutcome::Missing => BOUND_SAVE_MISSING,
        ExistingFileCheckOutcome::Unsafe => BOUND_SAVE_UNSAFE,
        ExistingFileCheckOutcome::ParentMissing => BOUND_SAVE_PARENT_MISSING,
        ExistingFileCheckOutcome::ParentNotDirectory => BOUND_SAVE_PARENT_NOT_DIRECTORY,
        ExistingFileCheckOutcome::UnsafePath => BOUND_SAVE_UNSAFE_PATH,
        ExistingFileCheckOutcome::PermissionDenied => BOUND_SAVE_PERMISSION,
        ExistingFileCheckOutcome::Unsupported => BOUND_SAVE_UNSUPPORTED,
        ExistingFileCheckOutcome::Unavailable | ExistingFileCheckOutcome::Failed => {
            BOUND_SAVE_OS_ERROR
        }
        ExistingFileCheckOutcome::Cancelled => BOUND_SAVE_CANCELLED,
    }
}

/// Bound-save results never report success: any check outcome is an explicit
/// refusal error, Stale fails closed, and a worker panic maps to a retryable
/// Failed error rather than a docs Unknown/reconcile lock.
pub(crate) fn bound_worker_feedback(
    result: SaveResult,
    outcome: Option<ExistingFileCheckOutcome>,
    panicked: bool,
) -> SaveFeedback {
    if result == SaveResult::Stale {
        return SaveFeedback::Error(BOUND_SAVE_STALE_RESULT);
    }
    let message = if panicked {
        BOUND_SAVE_WORKER_PANIC
    } else {
        outcome.map_or(BOUND_SAVE_WORKER_PANIC, bound_outcome_error)
    };
    SaveFeedback::Error(message)
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
