//! Deterministic attempt identity and finite commit-outcome mapping.

use nekooffice_storage::selected_file::SelectedFileWriteOutcome;
use nekooffice_storage::{AttemptId, CommitOutcome, RefusalReason};

const ATTEMPT_PREFIX: &str = "linux-selected-file-copy:";
const CREATE_ATTEMPT_PREFIX: &str = "linux-selected-file-create:";

/// Derive the commit attempt identity from the caller's non-zero tick only.
/// No clock, randomness, PID or global state participates, so the same tick
/// yields the same id and distinct ticks cannot collide.
pub(super) fn attempt_id_for(attempt: u64) -> AttemptId {
    AttemptId(format!("{ATTEMPT_PREFIX}{attempt}"))
}

/// Create-with-baseline uses its own deterministic prefix so it cannot share
/// an observation entry with the old save-copy attempt identity.
pub(super) fn create_attempt_id_for(attempt: u64) -> AttemptId {
    AttemptId(format!("{CREATE_ATTEMPT_PREFIX}{attempt}"))
}

/// Map one `NotPublished` refusal reason. Existing targets (from any leaf
/// type) and cancellation are distinct; target-change/read/unsafe-replace
/// conflicts stay a conflict instead of looking like a fresh absence.
pub(super) fn map_refusal(reason: RefusalReason) -> SelectedFileWriteOutcome {
    match reason {
        RefusalReason::AlreadyExists => SelectedFileWriteOutcome::TargetExists,
        RefusalReason::TargetChanged
        | RefusalReason::TargetUnreadable
        | RefusalReason::UnsafeReplace => SelectedFileWriteOutcome::TargetConflict,
        RefusalReason::Cancelled => SelectedFileWriteOutcome::Cancelled,
        RefusalReason::CandidateRejected
        | RefusalReason::PersistenceFailed
        | RefusalReason::LeaseLost => SelectedFileWriteOutcome::Failed,
    }
}

/// Map the synchronous commit driver's terminal outcome. A missing terminal
/// outcome and any reconciliation state are never reported as a created file.
pub(super) fn map_outcome(outcome: Option<&CommitOutcome>) -> SelectedFileWriteOutcome {
    match outcome {
        Some(CommitOutcome::Committed(_)) => SelectedFileWriteOutcome::Created,
        Some(CommitOutcome::NotPublished(reason)) => map_refusal(*reason),
        Some(CommitOutcome::Reconcile(_)) | None => SelectedFileWriteOutcome::Unconfirmed,
    }
}
