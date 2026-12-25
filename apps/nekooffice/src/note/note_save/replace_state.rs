//! Frozen copy and outcome mapping for replacing an already-bound Markdown file.
//!
//! The preflight and replacement ports have separate failure vocabularies so
//! callers never blur "checked" with "written". Both share the replace success
//! copy and fail closed on stale, cancelled, unknown and panicked workers.

use nekooffice_docs::{SaveOutcome, SaveResult};
use nekooffice_localization::MessageId;
use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplaceRequestError,
};
use nekooffice_platform::save_history::HistoryCaptureOutcome;
use nekooffice_platform::{CreatedFileBaseline, ExistingFileCheckOutcome};

use super::state::SaveFeedback;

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

pub(crate) fn history_capture_failure_text(outcome: &HistoryCaptureOutcome) -> MessageId {
    match outcome {
        HistoryCaptureOutcome::TooLarge => MessageId::NoteReplaceHistoryTooLarge,
        HistoryCaptureOutcome::Cancelled => MessageId::NoteReplaceCancelled,
        _ => MessageId::NoteReplaceHistoryUnavailable,
    }
}

pub(crate) fn history_warning(
    outcome: Option<&BoundWorkerOutcome>,
    panicked: bool,
) -> Option<MessageId> {
    if panicked {
        return None;
    }
    match outcome.and_then(BoundWorkerOutcome::history) {
        Some(HistoryAftermath::ConfirmPending) => Some(MessageId::NoteReplaceHistoryPendingWarning),
        Some(HistoryAftermath::ConfirmedPruneDeferred) => {
            Some(MessageId::NoteReplacePruneDeferredWarning)
        }
        _ => None,
    }
}

pub(crate) fn preflight_outcome_error(outcome: ExistingFileCheckOutcome) -> MessageId {
    match outcome {
        ExistingFileCheckOutcome::MatchesBaseline => MessageId::NoteReplaceFailed,
        ExistingFileCheckOutcome::Changed => MessageId::NoteReplaceChanged,
        ExistingFileCheckOutcome::Missing => MessageId::NoteReplaceMissing,
        ExistingFileCheckOutcome::Unsafe => MessageId::NoteReplacePreflightUnsafe,
        ExistingFileCheckOutcome::ParentMissing => MessageId::NoteReplaceParentMissing,
        ExistingFileCheckOutcome::ParentNotDirectory => MessageId::NoteReplaceParentNotDirectory,
        ExistingFileCheckOutcome::UnsafePath => MessageId::NoteReplaceUnsafePath,
        ExistingFileCheckOutcome::PermissionDenied => MessageId::NoteReplacePreflightPermission,
        ExistingFileCheckOutcome::Unsupported => MessageId::NoteReplacePreflightUnsupported,
        ExistingFileCheckOutcome::Unavailable | ExistingFileCheckOutcome::Failed => {
            MessageId::NoteReplacePreflightOsError
        }
        ExistingFileCheckOutcome::Cancelled => MessageId::NoteReplaceCancelled,
    }
}

pub(crate) fn replace_outcome_error(outcome: &ExistingFileReplaceOutcome) -> MessageId {
    match outcome {
        ExistingFileReplaceOutcome::Replaced { .. } => MessageId::NoteReplaceFailed,
        ExistingFileReplaceOutcome::Changed => MessageId::NoteReplaceChanged,
        ExistingFileReplaceOutcome::Missing => MessageId::NoteReplaceMissing,
        ExistingFileReplaceOutcome::Unsafe => MessageId::NoteReplaceUnsafe,
        ExistingFileReplaceOutcome::UnsafeMetadata => MessageId::NoteReplaceUnsafeMetadata,
        ExistingFileReplaceOutcome::UnsafeParent => MessageId::NoteReplaceUnsafeParent,
        ExistingFileReplaceOutcome::ParentMissing => MessageId::NoteReplaceParentMissing,
        ExistingFileReplaceOutcome::ParentNotDirectory => MessageId::NoteReplaceParentNotDirectory,
        ExistingFileReplaceOutcome::UnsafePath => MessageId::NoteReplaceUnsafePath,
        ExistingFileReplaceOutcome::PermissionDenied => MessageId::NoteReplacePermission,
        ExistingFileReplaceOutcome::Unsupported => MessageId::NoteReplaceUnsupported,
        ExistingFileReplaceOutcome::Unavailable => MessageId::NoteReplaceUnsupported,
        ExistingFileReplaceOutcome::Cancelled => MessageId::NoteReplaceCancelled,
        ExistingFileReplaceOutcome::RecoveryFailed => MessageId::NoteReplaceRecoveryFailed,
        ExistingFileReplaceOutcome::StageFailed => MessageId::NoteReplaceStageFailed,
        ExistingFileReplaceOutcome::Failed => MessageId::NoteReplaceFailed,
        ExistingFileReplaceOutcome::Unknown => MessageId::NoteReplaceUnknown,
    }
}

pub(crate) fn replace_request_error(error: ExistingFileReplaceRequestError) -> MessageId {
    match error {
        ExistingFileReplaceRequestError::AttemptZero => MessageId::NoteSaveBoundStartFailed,
        ExistingFileReplaceRequestError::TooLarge => MessageId::NoteReplaceTooLarge,
    }
}

fn bound_failure_copy(outcome: Option<&BoundWorkerOutcome>) -> MessageId {
    match outcome {
        Some(BoundWorkerOutcome::Preflight(outcome)) => preflight_outcome_error(*outcome),
        Some(BoundWorkerOutcome::ReplaceRequest(error)) => replace_request_error(*error),
        Some(BoundWorkerOutcome::HistoryCapture(capture)) => history_capture_failure_text(capture),
        Some(BoundWorkerOutcome::Replace(outcome)) => replace_outcome_error(outcome),
        Some(BoundWorkerOutcome::Completed(completed)) => replace_outcome_error(&completed.replace),
        None => MessageId::NoteReplaceFailed,
    }
}

pub(crate) fn bound_worker_feedback(
    result: SaveResult,
    outcome: Option<&BoundWorkerOutcome>,
    panicked: bool,
) -> SaveFeedback {
    if result == SaveResult::Stale {
        if outcome.is_some_and(BoundWorkerOutcome::is_replaced) {
            return SaveFeedback::Error(MessageId::NoteReplaceReplacedStale);
        }
        return SaveFeedback::Error(MessageId::NoteReplaceStaleResult);
    }
    match result {
        SaveResult::Clean => SaveFeedback::Status(MessageId::NoteReplaceSaved),
        SaveResult::StillDirty => SaveFeedback::Status(MessageId::NoteSaveStillDirty),
        SaveResult::Cancelled => SaveFeedback::Error(MessageId::NoteReplaceCancelled),
        SaveResult::Failed => SaveFeedback::Error(if panicked {
            MessageId::NoteReplaceWorkerPanic
        } else {
            bound_failure_copy(outcome)
        }),
        SaveResult::Unknown => SaveFeedback::Error(if panicked {
            MessageId::NoteReplaceWorkerPanic
        } else if matches!(outcome, Some(BoundWorkerOutcome::Replace(_)))
            || matches!(
                outcome.and_then(BoundWorkerOutcome::history),
                Some(HistoryAftermath::UnknownRetained)
            )
        {
            MessageId::NoteReplaceUnknown
        } else {
            MessageId::NoteReplaceUnknownNoHistory
        }),
        SaveResult::Stale => SaveFeedback::Error(MessageId::NoteReplaceStaleResult),
    }
}
