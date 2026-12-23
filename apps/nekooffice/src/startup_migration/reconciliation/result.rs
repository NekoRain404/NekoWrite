//! Pure presentation state and frozen copy for the read-only pending migration
//! intent review. No IO, port call or marker write lives here.

use nekooffice_migration::reconciliation::{MigrationReviewOutcome, RecordedIntentSummary};

pub(in crate::startup_migration) const ACTION_TEXT: &str =
    "Review pending migration intent (read-only)";
pub(in crate::startup_migration) const TITLE_TEXT: &str = "Pending migration intent (read-only)";
pub(in crate::startup_migration) const NOTE_TEXT: &str = "Read-only review of the pending migration intent marker. Nothing is migrated, verified, overwritten, or deleted.";
pub(in crate::startup_migration) const CURRENT_SOURCE_LABEL_TEXT: &str =
    "Current legacy location (unverified)";
pub(in crate::startup_migration) const CURRENT_TARGET_LABEL_TEXT: &str =
    "Current proposed location";
pub(in crate::startup_migration) const MARKER_LABEL_TEXT: &str = "Pending migration intent marker";
pub(in crate::startup_migration) const RUNNING_MESSAGE_TEXT: &str =
    "Reading the pending migration intent marker (read-only)…";
pub(in crate::startup_migration) const RUNNING_NOTE_TEXT: &str = "Closing returns to Home; the read already in progress is not interrupted and its late result is discarded.";
pub(in crate::startup_migration) const RECORD_SOURCE_LABEL_TEXT: &str = "Recorded legacy source";
pub(in crate::startup_migration) const RECORD_TARGET_LABEL_TEXT: &str = "Recorded proposed target";
pub(in crate::startup_migration) const RECHECK_TEXT: &str = "Check data locations";
pub(in crate::startup_migration) const CLOSE_TEXT: &str = "Close";

pub(in crate::startup_migration) const MATCHES_CURRENT_TEXT: &str = "The pending migration intent record is well-formed and references the locations checked in this review. This read-only review does not verify either location, does not make either root migratable or verified, and does not authorize migration. No migration has been performed.";
pub(in crate::startup_migration) const DIFFERENT_TEXT: &str = "The pending migration intent record is well-formed but references different locations than the current checked locations. This read-only review does not verify either location or authorize migration. Do not migrate from it; reconciliation is still required.";
pub(in crate::startup_migration) const INVALID_RECORD_TEXT: &str = "The pending migration intent record is invalid, unsupported, or damaged. No migration is authorized.";
pub(in crate::startup_migration) const MARKER_ABSENT_TEXT: &str =
    "The pending migration intent marker no longer exists. Re-run Check data locations.";
pub(in crate::startup_migration) const SLOT_UNSAFE_PATH_TEXT: &str =
    "The pending migration intent marker is a symlink or contains a symlink; it was not followed.";
pub(in crate::startup_migration) const SLOT_NOT_REGULAR_TEXT: &str =
    "The pending migration intent marker is not a regular file.";
pub(in crate::startup_migration) const SLOT_OVERSIZED_TEXT: &str =
    "The pending migration intent marker is larger than the supported limit.";
pub(in crate::startup_migration) const SLOT_PERMISSION_DENIED_TEXT: &str =
    "The pending migration intent marker could not be read: permission denied.";
pub(in crate::startup_migration) const SLOT_UNSUPPORTED_TEXT: &str =
    "The required safe marker open is not supported here; no fallback was attempted.";
pub(in crate::startup_migration) const SLOT_BASE_MISSING_TEXT: &str =
    "The marker location no longer exists.";
pub(in crate::startup_migration) const SLOT_BASE_NOT_DIRECTORY_TEXT: &str =
    "The marker location is not a directory.";
pub(in crate::startup_migration) const SLOT_UNAVAILABLE_TEXT: &str =
    "The pending migration intent marker could not be read because of an operating-system error.";
pub(in crate::startup_migration) const BUSY_TEXT: &str =
    "The previous operation is still finishing; retry after it returns.";
pub(in crate::startup_migration) const STALE_TEXT: &str =
    "The checked data locations are no longer current; re-run Check data locations.";
pub(in crate::startup_migration) const TICKET_EXHAUSTED_TEXT: &str =
    "Could not start the review because the in-memory ticket is exhausted.";
pub(in crate::startup_migration) const EPOCH_EXHAUSTED_TEXT: &str =
    "Could not start the review because the invalidation epoch is exhausted.";
pub(in crate::startup_migration) const WORKER_FAILED_TEXT: &str =
    "The review worker stopped unexpectedly. Nothing was migrated, overwritten, or deleted.";
pub(in crate::startup_migration) const MALFORMED_TEXT: &str =
    "The review result was malformed and was rejected.";

/// Escaped current paths bound into the review panel; raw bytes live only in
/// the re-validated binding and never reach a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::startup_migration) struct ReconciliationPaths {
    pub(in crate::startup_migration) source_display: String,
    pub(in crate::startup_migration) target_display: String,
    pub(in crate::startup_migration) marker_display: String,
}

/// Finite app-side review outcome wrapper; `Busy`, `Stale`, ticket/epoch
/// exhaustion and `WorkerFailed` exist only here and never alter migration's
/// enum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::startup_migration) enum ReconciliationOutcome {
    MatchesCurrent(RecordedIntentSummary),
    Different(RecordedIntentSummary),
    InvalidRecord,
    MarkerAbsent,
    SlotBaseMissing,
    SlotBaseNotDirectory,
    SlotUnsafePath,
    SlotNotRegular,
    SlotOversized,
    SlotPermissionDenied,
    SlotUnsupported,
    SlotUnavailable,
    Malformed,
    Busy,
    Stale,
    TicketExhausted,
    EpochExhausted,
    WorkerFailed,
}

impl ReconciliationOutcome {
    pub(super) fn from_migration(outcome: MigrationReviewOutcome) -> Self {
        match outcome {
            MigrationReviewOutcome::MatchesCurrent(summary) => Self::MatchesCurrent(summary),
            MigrationReviewOutcome::Different(summary) => Self::Different(summary),
            MigrationReviewOutcome::InvalidRecord => Self::InvalidRecord,
            MigrationReviewOutcome::MarkerAbsent => Self::MarkerAbsent,
            MigrationReviewOutcome::SlotBaseMissing => Self::SlotBaseMissing,
            MigrationReviewOutcome::SlotBaseNotDirectory => Self::SlotBaseNotDirectory,
            MigrationReviewOutcome::SlotUnsafePath => Self::SlotUnsafePath,
            MigrationReviewOutcome::SlotNotRegular => Self::SlotNotRegular,
            MigrationReviewOutcome::SlotOversized => Self::SlotOversized,
            MigrationReviewOutcome::SlotPermissionDenied => Self::SlotPermissionDenied,
            MigrationReviewOutcome::SlotUnsupported => Self::SlotUnsupported,
            MigrationReviewOutcome::SlotUnavailable => Self::SlotUnavailable,
            MigrationReviewOutcome::Malformed => Self::Malformed,
        }
    }

    pub(in crate::startup_migration) fn message(&self) -> &'static str {
        match self {
            Self::MatchesCurrent(_) => MATCHES_CURRENT_TEXT,
            Self::Different(_) => DIFFERENT_TEXT,
            Self::InvalidRecord => INVALID_RECORD_TEXT,
            Self::MarkerAbsent => MARKER_ABSENT_TEXT,
            Self::SlotBaseMissing => SLOT_BASE_MISSING_TEXT,
            Self::SlotBaseNotDirectory => SLOT_BASE_NOT_DIRECTORY_TEXT,
            Self::SlotUnsafePath => SLOT_UNSAFE_PATH_TEXT,
            Self::SlotNotRegular => SLOT_NOT_REGULAR_TEXT,
            Self::SlotOversized => SLOT_OVERSIZED_TEXT,
            Self::SlotPermissionDenied => SLOT_PERMISSION_DENIED_TEXT,
            Self::SlotUnsupported => SLOT_UNSUPPORTED_TEXT,
            Self::SlotUnavailable => SLOT_UNAVAILABLE_TEXT,
            Self::Malformed => MALFORMED_TEXT,
            Self::Busy => BUSY_TEXT,
            Self::Stale => STALE_TEXT,
            Self::TicketExhausted => TICKET_EXHAUSTED_TEXT,
            Self::EpochExhausted => EPOCH_EXHAUSTED_TEXT,
            Self::WorkerFailed => WORKER_FAILED_TEXT,
        }
    }

    /// Only a well-formed decoded record exposes recorded fields; every other
    /// status keeps those selectors out of the tree.
    pub(in crate::startup_migration) fn summary(&self) -> Option<&RecordedIntentSummary> {
        match self {
            Self::MatchesCurrent(summary) | Self::Different(summary) => Some(summary),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::startup_migration) enum ReconciliationView {
    Idle,
    Running(ReconciliationPaths),
    Outcome(ReconciliationPaths, ReconciliationOutcome),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_copy_contains_read_only_and_no_authorization_wording() {
        assert!(MATCHES_CURRENT_TEXT.contains("does not authorize migration"));
        assert!(MATCHES_CURRENT_TEXT.contains("does not verify either location"));
        assert!(MATCHES_CURRENT_TEXT.contains("No migration has been performed."));
        assert!(DIFFERENT_TEXT.contains("does not verify either location or authorize migration"));
        assert!(!MATCHES_CURRENT_TEXT.contains("valid"));
        assert!(MALFORMED_TEXT.contains("malformed"));
        assert!(TICKET_EXHAUSTED_TEXT.contains("ticket is exhausted"));
        assert!(EPOCH_EXHAUSTED_TEXT.contains("epoch is exhausted"));
        assert_ne!(TICKET_EXHAUSTED_TEXT, EPOCH_EXHAUSTED_TEXT);
    }

    #[test]
    fn app_side_outcomes_map_to_distinct_frozen_sentences() {
        for (outcome, expected) in [
            (ReconciliationOutcome::InvalidRecord, INVALID_RECORD_TEXT),
            (ReconciliationOutcome::MarkerAbsent, MARKER_ABSENT_TEXT),
            (
                ReconciliationOutcome::SlotBaseMissing,
                SLOT_BASE_MISSING_TEXT,
            ),
            (
                ReconciliationOutcome::SlotBaseNotDirectory,
                SLOT_BASE_NOT_DIRECTORY_TEXT,
            ),
            (ReconciliationOutcome::SlotUnsafePath, SLOT_UNSAFE_PATH_TEXT),
            (ReconciliationOutcome::SlotNotRegular, SLOT_NOT_REGULAR_TEXT),
            (ReconciliationOutcome::SlotOversized, SLOT_OVERSIZED_TEXT),
            (
                ReconciliationOutcome::SlotPermissionDenied,
                SLOT_PERMISSION_DENIED_TEXT,
            ),
            (
                ReconciliationOutcome::SlotUnsupported,
                SLOT_UNSUPPORTED_TEXT,
            ),
            (
                ReconciliationOutcome::SlotUnavailable,
                SLOT_UNAVAILABLE_TEXT,
            ),
            (ReconciliationOutcome::Malformed, MALFORMED_TEXT),
            (ReconciliationOutcome::Busy, BUSY_TEXT),
            (ReconciliationOutcome::Stale, STALE_TEXT),
            (
                ReconciliationOutcome::TicketExhausted,
                TICKET_EXHAUSTED_TEXT,
            ),
            (ReconciliationOutcome::EpochExhausted, EPOCH_EXHAUSTED_TEXT),
            (ReconciliationOutcome::WorkerFailed, WORKER_FAILED_TEXT),
        ] {
            assert_eq!(outcome.message(), expected);
            assert!(outcome.summary().is_none());
        }
        assert!(MATCHES_CURRENT_TEXT.contains("does not authorize migration"));
        assert!(MATCHES_CURRENT_TEXT.contains("does not verify either location"));
        assert!(MATCHES_CURRENT_TEXT.contains("No migration has been performed."));
        assert!(DIFFERENT_TEXT.contains("does not verify either location or authorize migration"));
        assert!(!MATCHES_CURRENT_TEXT.contains("valid"));
        assert!(MALFORMED_TEXT.contains("malformed"));
        assert!(TICKET_EXHAUSTED_TEXT.contains("ticket is exhausted"));
        assert!(EPOCH_EXHAUSTED_TEXT.contains("epoch is exhausted"));
        assert_ne!(TICKET_EXHAUSTED_TEXT, EPOCH_EXHAUSTED_TEXT);
    }
}
