//! Synchronous service mapping for the create-only pending migration intent
//! marker. All OS work stays behind the injected [`MarkerSlotPort`] and the
//! shared storage commit state machine; this module reads no clock, randomness
//! or global state and exposes no retry write path.

use nekooffice_storage::CommitOutcome;

use crate::persisted_intent::{AttemptId, RefusalReason, execute_create_only_attempt};

use super::codec::MigrationIntentRecord;
use super::{
    CancelFlag, MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
    MigrationIntentBinding, MigrationIntentOutcome,
};

fn slot_failure_outcome(failure: MarkerSlotFailure) -> MigrationIntentOutcome {
    match failure {
        MarkerSlotFailure::BaseMissing => MigrationIntentOutcome::SlotBaseMissing,
        MarkerSlotFailure::BaseNotDirectory => MigrationIntentOutcome::SlotBaseNotDirectory,
        MarkerSlotFailure::UnsafePath => MigrationIntentOutcome::SlotUnsafePath,
        MarkerSlotFailure::NotRegular => MigrationIntentOutcome::SlotNotRegular,
        MarkerSlotFailure::Oversized => MigrationIntentOutcome::SlotOversized,
        MarkerSlotFailure::PermissionDenied => MigrationIntentOutcome::SlotPermissionDenied,
        MarkerSlotFailure::Unsupported => MigrationIntentOutcome::SlotUnsupported,
        MarkerSlotFailure::Unavailable => MigrationIntentOutcome::SlotUnavailable,
    }
}

fn present_record(outcome: Result<MarkerInspectOutcome, MarkerSlotFailure>) -> Option<Vec<u8>> {
    match outcome {
        Ok(MarkerInspectOutcome::Present(bytes)) => Some(bytes.bytes().to_vec()),
        Ok(MarkerInspectOutcome::Absent) | Err(_) => None,
    }
}

fn classify_existing(
    binding: &MigrationIntentBinding,
    request: &MarkerSlotRequest,
    port: &dyn MarkerSlotPort,
) -> MigrationIntentOutcome {
    let Some(bytes) = present_record(port.inspect(request)) else {
        // An absent or unreadable slot after AlreadyExists proves neither that
        // no marker exists nor that this attempt created one.
        return MigrationIntentOutcome::Unconfirmed;
    };
    match MigrationIntentRecord::decode(&bytes) {
        Err(_) => MigrationIntentOutcome::ExistingInvalid,
        Ok(record) => {
            if binding.matches_record(&record) {
                MigrationIntentOutcome::ExistingMatching
            } else {
                MigrationIntentOutcome::ExistingDifferent
            }
        }
    }
}

fn classify_after_commit(
    binding: &MigrationIntentBinding,
    request: &MarkerSlotRequest,
    record_bytes: &[u8],
    port: &dyn MarkerSlotPort,
) -> MigrationIntentOutcome {
    let Some(bytes) = present_record(port.inspect(request)) else {
        return MigrationIntentOutcome::Unconfirmed;
    };
    if bytes != record_bytes {
        return MigrationIntentOutcome::UnconfirmedChanged;
    }
    match MigrationIntentRecord::decode(&bytes) {
        Ok(record) if binding.matches_record(&record) => MigrationIntentOutcome::Recorded,
        Ok(_) | Err(_) => MigrationIntentOutcome::UnconfirmedChanged,
    }
}

/// Record one pending migration intent marker using the shared create-only
/// commit driver and the injected slot adapter.
///
/// The caller supplies a worker-minted monotonic `attempt_id` and the shared
/// `cancel` flag; cancellation is polled only at commit command boundaries.
/// The result never grants a verified root, migration permission or retry.
pub fn record_migration_intent(
    binding: &MigrationIntentBinding,
    request: &MarkerSlotRequest,
    record_bytes: &[u8],
    attempt_id: AttemptId,
    port: &dyn MarkerSlotPort,
    cancel: &CancelFlag,
) -> MigrationIntentOutcome {
    // The request must come from this binding's own snapshot; a mismatched
    // slot could publish into one directory and verify another, so both
    // wiring checks fail closed before any port call.
    if request != binding.slot_request() {
        return MigrationIntentOutcome::MalformedResult;
    }
    // Reject bytes that are not this binding's canonical record before any
    // port call so a caller wiring bug can never write a foreign marker.
    if record_bytes != binding.record_bytes().as_slice() {
        return MigrationIntentOutcome::MalformedResult;
    }
    let mut commit_port = match port.bind_commit_port(request) {
        Ok(commit_port) => commit_port,
        Err(failure) => return slot_failure_outcome(failure),
    };
    let attempt = execute_create_only_attempt(
        attempt_id,
        record_bytes.to_vec(),
        commit_port.as_mut(),
        || cancel.is_cancelled(),
    );
    match attempt.outcome() {
        Some(CommitOutcome::Committed(_)) => {
            classify_after_commit(binding, request, record_bytes, port)
        }
        Some(CommitOutcome::NotPublished(RefusalReason::AlreadyExists)) => {
            classify_existing(binding, request, port)
        }
        Some(CommitOutcome::NotPublished(RefusalReason::Cancelled)) => {
            MigrationIntentOutcome::NotPublishedCancelled
        }
        Some(CommitOutcome::NotPublished(_)) => MigrationIntentOutcome::NotPublishedOther,
        Some(CommitOutcome::Reconcile(_)) => MigrationIntentOutcome::Unconfirmed,
        // The synchronous driver always returns a terminal outcome; a missing
        // one is treated as a malformed result, never as success.
        None => MigrationIntentOutcome::MalformedResult,
    }
}
