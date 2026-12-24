//! Frozen copy and outcome mapping for replacing an already-bound Markdown file.
//!
//! The preflight and replacement ports have separate failure vocabularies so
//! callers never blur "checked" with "written". Both share the replace success
//! copy and fail closed on stale, cancelled, unknown and panicked workers.

use nekooffice_docs::{SaveOutcome, SaveResult};
use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplaceRequestError,
};
use nekooffice_platform::save_history::HistoryCaptureOutcome;
use nekooffice_platform::{CreatedFileBaseline, ExistingFileCheckOutcome};

use super::state::{BOUND_SAVE_START_FAILED, SaveFeedback};

pub(crate) const REPLACE_SAVED_STATUS: &str = "Saved to the file.";
pub(crate) const REPLACE_STILL_DIRTY_STATUS: &str =
    "Saved the captured version; newer edits are still unsaved.";

pub(crate) const REPLACE_SAVE_CHANGED: &str = "The file or its folder changed on disk since it was last saved; nothing was overwritten. Use Save a copy to keep your version.";
pub(crate) const REPLACE_SAVE_MISSING: &str = "The saved file no longer exists; nothing was overwritten. Use Save a copy to create a new file.";
pub(crate) const REPLACE_SAVE_UNSAFE: &str = "The saved file is not a safe single-link regular file owned by you; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_UNSAFE_METADATA: &str = "The saved file's permissions, ownership, ACL, or extended attributes cannot be preserved safely; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_UNSAFE_PARENT: &str = "The saved file's folder is not safe for atomic replacement; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_PARENT_MISSING: &str = "The saved file's folder no longer exists; nothing was overwritten. Use Save a copy to create a new file.";
pub(crate) const REPLACE_SAVE_PARENT_NOT_DIRECTORY: &str = "The saved file's parent is not a directory; nothing was overwritten. Use Save a copy to create a new file.";
pub(crate) const REPLACE_SAVE_UNSAFE_PATH: &str = "The saved path contains a symlink; it was not followed and nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_PERMISSION: &str = "The saved file or its folder could not be written: permission denied; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_UNSUPPORTED: &str = "Safe replacement is not supported for this file or filesystem; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_UNAVAILABLE: &str = REPLACE_SAVE_UNSUPPORTED;
pub(crate) const REPLACE_SAVE_RECOVERY_FAILED: &str = "The current version could not be preserved for safe replacement; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_STAGE_FAILED: &str = "The new version could not be prepared for safe replacement; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_FAILED: &str = "The file could not be saved because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_TOO_LARGE: &str = "The note is larger than the 8 MiB save limit; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_TICKET_EXHAUSTED: &str = "Could not start saving because the in-memory ticket is exhausted; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const REPLACE_SAVE_CANCELLED: &str =
    "Saving was cancelled before the file was replaced; nothing was overwritten.";
pub(crate) const REPLACE_SAVE_UNKNOWN: &str = "The save could not be confirmed; the file may or may not have been replaced. Saving and closing are blocked because the result is unknown. The previous version is retained for reconciliation and is not shown as a confirmed backup.";
pub(crate) const REPLACE_SAVE_WORKER_PANIC: &str = "The save worker stopped unexpectedly. The file may or may not have been replaced; saving and closing are blocked because the result is unknown.";
pub(crate) const REPLACE_SAVE_UNKNOWN_NO_HISTORY: &str = "The save could not be confirmed; the file may or may not have been replaced. Saving and closing are blocked because the result is unknown.";
pub(crate) const REPLACE_SAVE_STALE_RESULT: &str = "The save result could not be applied because the tab state changed; the file may or may not have been replaced.";
pub(crate) const REPLACE_SAVE_REPLACED_STALE: &str = "The file was replaced, but the tab changed before the save could be applied; this tab was not marked saved.";
pub(crate) const REPLACE_SAVE_HISTORY_UNAVAILABLE: &str = "The file was not overwritten because the previous version could not be saved to history. Nothing was changed.";
pub(crate) const REPLACE_SAVE_HISTORY_TOO_LARGE: &str = "The previous version is larger than the 20 MB history limit, so the file was not overwritten. No history version was saved.";
pub(crate) const REPLACE_SAVE_HISTORY_PENDING_WARNING: &str = "The file was replaced, but the previous version could not be confirmed in history yet. It is retained for reconciliation and is not shown as a confirmed backup.";
pub(crate) const REPLACE_SAVE_PRUNE_DEFERRED_WARNING: &str = "The file was replaced and the history version was confirmed, but older history versions could not be pruned yet. They are still retained.";

pub(crate) const PREFLIGHT_UNSAFE_TEXT: &str = "The saved path is not a safe single-link regular file; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const PREFLIGHT_PERMISSION_TEXT: &str = "The saved file could not be checked: permission denied; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const PREFLIGHT_UNSUPPORTED_TEXT: &str = "Checking this file safely is not supported here; nothing was overwritten. Use Save a copy to a new file.";
pub(crate) const PREFLIGHT_OS_ERROR_TEXT: &str = "The saved file could not be checked because of an operating-system error; nothing was overwritten. Use Save a copy to a new file.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HistoryAftermath {
    None,
    Empty,
    Confirmed { pruned: u64 },
    ConfirmedPruneDeferred,
    ConfirmPending,
    UnknownRetained,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BoundWorkerCompleted {
    pub(crate) replace: ExistingFileReplaceOutcome,
    pub(crate) history: HistoryAftermath,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BoundWorkerOutcome {
    Preflight(ExistingFileCheckOutcome),
    ReplaceRequest(ExistingFileReplaceRequestError),
    HistoryCapture(HistoryCaptureOutcome),
    #[allow(dead_code)]
    Replace(ExistingFileReplaceOutcome),
    Completed(Box<BoundWorkerCompleted>),
}

impl BoundWorkerOutcome {
    pub(crate) fn physical_replace(&self) -> Option<&ExistingFileReplaceOutcome> {
        match self {
            Self::Replace(outcome) => Some(outcome),
            Self::Completed(completed) => Some(&completed.replace),
            _ => None,
        }
    }

    pub(crate) fn history(&self) -> Option<&HistoryAftermath> {
        match self {
            Self::Completed(completed) => Some(&completed.history),
            _ => None,
        }
    }

    pub(crate) fn is_replaced(&self) -> bool {
        matches!(
            self.physical_replace(),
            Some(ExistingFileReplaceOutcome::Replaced { .. })
        )
    }

    pub(crate) fn docs_outcome(&self) -> SaveOutcome {
        match self {
            Self::Preflight(ExistingFileCheckOutcome::Cancelled) => SaveOutcome::Cancelled,
            Self::Preflight(_) | Self::ReplaceRequest(_) => SaveOutcome::Failed,
            Self::HistoryCapture(capture) => match capture {
                HistoryCaptureOutcome::Cancelled => SaveOutcome::Cancelled,
                _ => SaveOutcome::Failed,
            },
            Self::Replace(outcome) => replace_docs_outcome(outcome),
            Self::Completed(completed) => replace_docs_outcome(&completed.replace),
        }
    }

    pub(crate) fn is_unknown(&self) -> bool {
        matches!(
            self.physical_replace(),
            Some(ExistingFileReplaceOutcome::Unknown)
        )
    }

    pub(crate) fn new_baseline(&self) -> Option<&CreatedFileBaseline> {
        match self.physical_replace() {
            Some(ExistingFileReplaceOutcome::Replaced { baseline }) => Some(baseline),
            _ => None,
        }
    }
}

fn replace_docs_outcome(outcome: &ExistingFileReplaceOutcome) -> SaveOutcome {
    match outcome {
        ExistingFileReplaceOutcome::Replaced { .. } => SaveOutcome::Saved,
        ExistingFileReplaceOutcome::Cancelled => SaveOutcome::Cancelled,
        ExistingFileReplaceOutcome::Unknown => SaveOutcome::Unknown,
        _ => SaveOutcome::Failed,
    }
}

pub(crate) fn history_capture_failure_text(outcome: &HistoryCaptureOutcome) -> &'static str {
    match outcome {
        HistoryCaptureOutcome::TooLarge => REPLACE_SAVE_HISTORY_TOO_LARGE,
        HistoryCaptureOutcome::Cancelled => REPLACE_SAVE_CANCELLED,
        _ => REPLACE_SAVE_HISTORY_UNAVAILABLE,
    }
}

pub(crate) fn history_warning(
    outcome: Option<&BoundWorkerOutcome>,
    panicked: bool,
) -> Option<&'static str> {
    if panicked {
        return None;
    }
    match outcome.and_then(BoundWorkerOutcome::history) {
        Some(HistoryAftermath::ConfirmPending) => Some(REPLACE_SAVE_HISTORY_PENDING_WARNING),
        Some(HistoryAftermath::ConfirmedPruneDeferred) => Some(REPLACE_SAVE_PRUNE_DEFERRED_WARNING),
        _ => None,
    }
}

pub(crate) fn preflight_outcome_error(outcome: ExistingFileCheckOutcome) -> &'static str {
    match outcome {
        ExistingFileCheckOutcome::MatchesBaseline => REPLACE_SAVE_FAILED,
        ExistingFileCheckOutcome::Changed => REPLACE_SAVE_CHANGED,
        ExistingFileCheckOutcome::Missing => REPLACE_SAVE_MISSING,
        ExistingFileCheckOutcome::Unsafe => PREFLIGHT_UNSAFE_TEXT,
        ExistingFileCheckOutcome::ParentMissing => REPLACE_SAVE_PARENT_MISSING,
        ExistingFileCheckOutcome::ParentNotDirectory => REPLACE_SAVE_PARENT_NOT_DIRECTORY,
        ExistingFileCheckOutcome::UnsafePath => REPLACE_SAVE_UNSAFE_PATH,
        ExistingFileCheckOutcome::PermissionDenied => PREFLIGHT_PERMISSION_TEXT,
        ExistingFileCheckOutcome::Unsupported => PREFLIGHT_UNSUPPORTED_TEXT,
        ExistingFileCheckOutcome::Unavailable | ExistingFileCheckOutcome::Failed => {
            PREFLIGHT_OS_ERROR_TEXT
        }
        ExistingFileCheckOutcome::Cancelled => REPLACE_SAVE_CANCELLED,
    }
}

pub(crate) fn replace_outcome_error(outcome: &ExistingFileReplaceOutcome) -> &'static str {
    match outcome {
        ExistingFileReplaceOutcome::Replaced { .. } => REPLACE_SAVE_FAILED,
        ExistingFileReplaceOutcome::Changed => REPLACE_SAVE_CHANGED,
        ExistingFileReplaceOutcome::Missing => REPLACE_SAVE_MISSING,
        ExistingFileReplaceOutcome::Unsafe => REPLACE_SAVE_UNSAFE,
        ExistingFileReplaceOutcome::UnsafeMetadata => REPLACE_SAVE_UNSAFE_METADATA,
        ExistingFileReplaceOutcome::UnsafeParent => REPLACE_SAVE_UNSAFE_PARENT,
        ExistingFileReplaceOutcome::ParentMissing => REPLACE_SAVE_PARENT_MISSING,
        ExistingFileReplaceOutcome::ParentNotDirectory => REPLACE_SAVE_PARENT_NOT_DIRECTORY,
        ExistingFileReplaceOutcome::UnsafePath => REPLACE_SAVE_UNSAFE_PATH,
        ExistingFileReplaceOutcome::PermissionDenied => REPLACE_SAVE_PERMISSION,
        ExistingFileReplaceOutcome::Unsupported => REPLACE_SAVE_UNSUPPORTED,
        ExistingFileReplaceOutcome::Unavailable => REPLACE_SAVE_UNAVAILABLE,
        ExistingFileReplaceOutcome::Cancelled => REPLACE_SAVE_CANCELLED,
        ExistingFileReplaceOutcome::RecoveryFailed => REPLACE_SAVE_RECOVERY_FAILED,
        ExistingFileReplaceOutcome::StageFailed => REPLACE_SAVE_STAGE_FAILED,
        ExistingFileReplaceOutcome::Failed => REPLACE_SAVE_FAILED,
        ExistingFileReplaceOutcome::Unknown => REPLACE_SAVE_UNKNOWN,
    }
}

pub(crate) fn replace_request_error(error: ExistingFileReplaceRequestError) -> &'static str {
    match error {
        ExistingFileReplaceRequestError::AttemptZero => BOUND_SAVE_START_FAILED,
        ExistingFileReplaceRequestError::TooLarge => REPLACE_SAVE_TOO_LARGE,
    }
}

fn bound_failure_copy(outcome: Option<&BoundWorkerOutcome>) -> &'static str {
    match outcome {
        Some(BoundWorkerOutcome::Preflight(outcome)) => preflight_outcome_error(*outcome),
        Some(BoundWorkerOutcome::ReplaceRequest(error)) => replace_request_error(*error),
        Some(BoundWorkerOutcome::HistoryCapture(capture)) => history_capture_failure_text(capture),
        Some(BoundWorkerOutcome::Replace(outcome)) => replace_outcome_error(outcome),
        Some(BoundWorkerOutcome::Completed(completed)) => replace_outcome_error(&completed.replace),
        None => REPLACE_SAVE_FAILED,
    }
}

pub(crate) fn bound_worker_feedback(
    result: SaveResult,
    outcome: Option<&BoundWorkerOutcome>,
    panicked: bool,
) -> SaveFeedback {
    if result == SaveResult::Stale {
        if outcome.is_some_and(BoundWorkerOutcome::is_replaced) {
            return SaveFeedback::Error(REPLACE_SAVE_REPLACED_STALE);
        }
        return SaveFeedback::Error(REPLACE_SAVE_STALE_RESULT);
    }
    match result {
        SaveResult::Clean => SaveFeedback::Status(REPLACE_SAVED_STATUS),
        SaveResult::StillDirty => SaveFeedback::Status(REPLACE_STILL_DIRTY_STATUS),
        SaveResult::Cancelled => SaveFeedback::Error(REPLACE_SAVE_CANCELLED),
        SaveResult::Failed => SaveFeedback::Error(if panicked {
            REPLACE_SAVE_WORKER_PANIC
        } else {
            bound_failure_copy(outcome)
        }),
        SaveResult::Unknown => SaveFeedback::Error(if panicked {
            REPLACE_SAVE_WORKER_PANIC
        } else if matches!(outcome, Some(BoundWorkerOutcome::Replace(_)))
            || matches!(
                outcome.and_then(BoundWorkerOutcome::history),
                Some(HistoryAftermath::UnknownRetained)
            )
        {
            REPLACE_SAVE_UNKNOWN
        } else {
            REPLACE_SAVE_UNKNOWN_NO_HISTORY
        }),
        SaveResult::Stale => SaveFeedback::Error(REPLACE_SAVE_STALE_RESULT),
    }
}
