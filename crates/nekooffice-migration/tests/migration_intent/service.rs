use std::thread;

use super::fixture::{FakeSlotPort, binding, id, other_binding, present_bytes};
use nekooffice_migration::migration_intent::{
    CancelFlag, MarkerInspectOutcome, MarkerSlotFailure, MigrationIntentBinding as B,
    MigrationIntentOutcome as O, record_migration_intent,
};
use nekooffice_storage::{
    Fingerprint, InspectOutcome, LeaseId, LeaseObservation, PublishOutcome, ReadBackOutcome,
    RefusalReason, StageOutcome, SyncOutcome, TargetIdentity, TargetObservation,
};

fn run(binding: &B, port: &FakeSlotPort, attempt: &str, cancel: &CancelFlag) -> O {
    record_migration_intent(
        binding,
        binding.slot_request(),
        &binding.record_bytes(),
        id(attempt),
        port,
        cancel,
    )
}

fn assert_never_claims_no_marker(outcome: O) {
    let message = outcome.message().to_ascii_lowercase();
    for phrase in [
        "no marker was created",
        "no marker created",
        "did not create",
    ] {
        assert!(
            !message.contains(phrase),
            "{outcome:?} must not claim no marker: {message}"
        );
    }
}

fn assert_single_thread(port: &FakeSlotPort, caller: thread::ThreadId) {
    let state = port.state();
    assert!(
        state
            .slot_bind_threads
            .iter()
            .all(|thread| *thread == caller)
    );
    assert!(
        state
            .slot_inspect_threads
            .iter()
            .all(|thread| *thread == caller)
    );
    assert!(state.commit_threads.iter().all(|thread| *thread == caller));
}

#[test]
fn confirmed_commit_with_matching_post_commit_inspect_records_once() {
    let binding = binding();
    let port = FakeSlotPort::new();
    let record = binding.record_bytes();
    port.push_slot_inspect(Ok(present_bytes(record.clone())));
    let cancel = CancelFlag::new();
    let caller = thread::current().id();
    let outcome = run(&binding, &port, "attempt-1", &cancel);
    assert_eq!(outcome, O::Recorded);
    assert!(outcome.is_recorded());
    assert_eq!(outcome.title(), "Migration intent recorded");
    assert!(
        outcome
            .message()
            .starts_with("A pending migration intent marker was recorded.")
    );
    assert!(
        outcome
            .message()
            .contains("Reconciliation is required before any migration.")
    );
    assert!(!outcome.message().to_ascii_lowercase().contains("no marker"));

    let state = port.state();
    assert_eq!(state.bind_calls, 1);
    assert_eq!(state.slot_inspect_calls, 1);
    assert_eq!(
        state
            .commit_calls
            .iter()
            .map(|(_, name)| *name)
            .collect::<Vec<_>>(),
        ["stage", "inspect", "publish", "sync", "read_back"]
    );
    assert!(
        state
            .commit_calls
            .iter()
            .all(|(attempt, _)| attempt == &id("attempt-1"))
    );
    assert_eq!(state.candidates, vec![record]);
    assert_eq!(
        state
            .candidates
            .iter()
            .filter(|bytes| **bytes == binding.record_bytes())
            .count(),
        1
    );
    assert!(state.staged.is_none());
    drop(state);
    assert_single_thread(&port, caller);
}

#[test]
fn slot_bind_failures_map_to_explicit_zero_write_outcomes() {
    let binding = binding();
    let cases = [
        (MarkerSlotFailure::BaseMissing, O::SlotBaseMissing),
        (MarkerSlotFailure::BaseNotDirectory, O::SlotBaseNotDirectory),
        (MarkerSlotFailure::UnsafePath, O::SlotUnsafePath),
        (MarkerSlotFailure::NotRegular, O::SlotNotRegular),
        (MarkerSlotFailure::Oversized, O::SlotOversized),
        (MarkerSlotFailure::PermissionDenied, O::SlotPermissionDenied),
        (MarkerSlotFailure::Unsupported, O::SlotUnsupported),
        (MarkerSlotFailure::Unavailable, O::SlotUnavailable),
    ];
    for (failure, expected) in cases {
        let port = FakeSlotPort::new();
        port.state().bind_failure = Some(failure);
        let outcome = run(&binding, &port, "slot-fail", &CancelFlag::new());
        assert_eq!(outcome, expected);
        assert_eq!(outcome.title(), "Migration intent not recorded");
        assert!(
            outcome
                .message()
                .ends_with("No marker was created by this attempt.")
        );
        assert!(!outcome.is_recorded());
        let state = port.state();
        assert_eq!(state.bind_calls, 1);
        assert_eq!(state.slot_inspect_calls, 0);
        assert!(state.commit_calls.is_empty());
        assert!(state.candidates.is_empty());
    }
}

fn seed_already_exists(port: &FakeSlotPort, present_during_inspect: bool) {
    if present_during_inspect {
        port.state().inner_inspect = Some(InspectOutcome::Observed(
            TargetObservation::Present(
                TargetIdentity("existing".to_owned()),
                Fingerprint("existing".to_owned()),
            ),
            LeaseObservation::None,
        ));
    } else {
        port.state().publish = Some(PublishOutcome::Refused(RefusalReason::AlreadyExists));
    }
}

#[test]
fn already_exists_classifies_matching_different_and_invalid_records_without_overwrite() {
    let binding = binding();
    let other = other_binding();
    let mut wrong_version = other.record_bytes();
    *wrong_version.last_mut().expect("nonempty") = b'2';
    for present_during_inspect in [true, false] {
        let expected_calls: &[&str] = if present_during_inspect {
            &["stage", "inspect", "discard"]
        } else {
            &["stage", "inspect", "publish"]
        };

        let port = FakeSlotPort::new();
        seed_already_exists(&port, present_during_inspect);
        port.push_slot_inspect(Ok(present_bytes(binding.record_bytes())));
        let outcome = run(&binding, &port, "exists-match", &CancelFlag::new());
        assert_eq!(outcome, O::ExistingMatching);
        assert!(!outcome.is_recorded());
        assert_ne!(outcome, O::Recorded);
        assert_eq!(outcome.title(), "Migration intent already recorded");
        assert_eq!(
            outcome.message(),
            "A matching pending migration intent marker already exists. Nothing was overwritten; reconciliation is required."
        );
        assert_never_claims_no_marker(outcome);
        let state = port.state();
        assert_eq!(state.bind_calls, 1);
        assert_eq!(state.slot_inspect_calls, 1);
        assert_eq!(
            state
                .commit_calls
                .iter()
                .map(|(_, name)| *name)
                .collect::<Vec<_>>(),
            expected_calls
        );
        assert_eq!(
            state
                .commit_calls
                .iter()
                .filter(|(_, name)| *name == "stage" || *name == "publish")
                .count(),
            if present_during_inspect { 1 } else { 2 }
        );
        drop(state);

        let port = FakeSlotPort::new();
        seed_already_exists(&port, present_during_inspect);
        port.push_slot_inspect(Ok(present_bytes(other.record_bytes())));
        let outcome = run(&binding, &port, "exists-different", &CancelFlag::new());
        assert_eq!(outcome, O::ExistingDifferent);
        assert_eq!(outcome.title(), "Migration intent not recorded");
        assert!(
            outcome
                .message()
                .contains("A different pending migration intent marker")
        );
        assert!(outcome.message().contains("Nothing was overwritten"));
        assert_never_claims_no_marker(outcome);
        assert_eq!(port.state().slot_inspect_calls, 1);
        drop(port);

        for invalid in [b"garbage".to_vec(), wrong_version.clone()] {
            let port = FakeSlotPort::new();
            seed_already_exists(&port, present_during_inspect);
            port.push_slot_inspect(Ok(present_bytes(invalid)));
            let outcome = run(&binding, &port, "exists-invalid", &CancelFlag::new());
            assert_eq!(outcome, O::ExistingInvalid);
            assert_eq!(outcome.title(), "Migration intent not recorded");
            assert!(
                outcome
                    .message()
                    .contains("is invalid, unsupported, or unreadable")
            );
            assert!(outcome.message().contains("Nothing was overwritten"));
            assert_never_claims_no_marker(outcome);
            assert_eq!(port.state().slot_inspect_calls, 1);
        }
    }
}

#[test]
fn already_exists_absent_or_failed_inspect_is_unconfirmed_not_absent() {
    let binding = binding();
    for present_during_inspect in [true, false] {
        let responses = [
            Ok(MarkerInspectOutcome::Absent),
            Err(MarkerSlotFailure::PermissionDenied),
            Err(MarkerSlotFailure::Unavailable),
            Err(MarkerSlotFailure::Oversized),
        ];
        for response in responses {
            let port = FakeSlotPort::new();
            seed_already_exists(&port, present_during_inspect);
            port.push_slot_inspect(response);
            let outcome = run(&binding, &port, "exists-uncertain", &CancelFlag::new());
            assert_eq!(outcome, O::Unconfirmed);
            assert_eq!(outcome.title(), "Migration intent not confirmed");
            assert!(outcome.message().contains("may or may not exist"));
            assert_never_claims_no_marker(outcome);
            assert_eq!(port.state().slot_inspect_calls, 1);
        }
    }
}

#[test]
fn post_commit_inspect_confirms_only_exact_candidate_bytes_and_matching_record() {
    let binding = binding();
    let other = other_binding();
    for changed in [other.record_bytes(), b"garbage".to_vec()] {
        let port = FakeSlotPort::new();
        port.push_slot_inspect(Ok(present_bytes(changed)));
        let outcome = run(&binding, &port, "changed", &CancelFlag::new());
        assert_eq!(outcome, O::UnconfirmedChanged);
        assert_eq!(outcome.title(), "Migration intent not confirmed");
        assert!(outcome.message().contains("changed after it was written"));
        assert_never_claims_no_marker(outcome);
        let state = port.state();
        assert_eq!(state.slot_inspect_calls, 1);
        assert_eq!(
            state
                .commit_calls
                .iter()
                .map(|(_, name)| *name)
                .collect::<Vec<_>>(),
            ["stage", "inspect", "publish", "sync", "read_back"]
        );
        assert_eq!(
            state
                .commit_calls
                .iter()
                .filter(|(_, n)| *n == "stage")
                .count(),
            1
        );
        drop(state);
    }

    let absent = FakeSlotPort::new();
    absent.push_slot_inspect(Ok(MarkerInspectOutcome::Absent));
    let outcome = run(&binding, &absent, "absent-after", &CancelFlag::new());
    assert_eq!(outcome, O::Unconfirmed);
    assert!(outcome.message().contains("could not be confirmed"));
    assert!(outcome.message().contains("may or may not exist"));
    assert_never_claims_no_marker(outcome);
    assert_eq!(absent.state().slot_inspect_calls, 1);

    let failures = [
        MarkerSlotFailure::BaseMissing,
        MarkerSlotFailure::BaseNotDirectory,
        MarkerSlotFailure::UnsafePath,
        MarkerSlotFailure::NotRegular,
        MarkerSlotFailure::Oversized,
        MarkerSlotFailure::PermissionDenied,
        MarkerSlotFailure::Unsupported,
        MarkerSlotFailure::Unavailable,
    ];
    for failure in failures {
        let port = FakeSlotPort::new();
        port.push_slot_inspect(Err(failure));
        let outcome = run(&binding, &port, "failed-after", &CancelFlag::new());
        assert_eq!(outcome, O::Unconfirmed);
        assert_eq!(outcome.title(), "Migration intent not confirmed");
        assert!(outcome.message().contains("may or may not exist"));
        assert_never_claims_no_marker(outcome);
        assert_eq!(port.state().slot_inspect_calls, 1);
    }
}

#[test]
fn cancellation_splits_not_published_before_publish_from_unconfirmed_after() {
    let binding = binding();
    let pre_cancelled = CancelFlag::new();
    pre_cancelled.cancel();
    let port = FakeSlotPort::new();
    let outcome = run(&binding, &port, "pre-cancel", &pre_cancelled);
    assert_eq!(outcome, O::NotPublishedCancelled);
    assert_eq!(outcome.title(), "Migration intent not recorded");
    assert_eq!(
        outcome.message(),
        "Recording was cancelled before the marker was published. This attempt did not create a marker."
    );
    let state = port.state();
    assert_eq!(state.bind_calls, 1);
    assert!(state.commit_calls.is_empty());
    assert_eq!(state.slot_inspect_calls, 0);
    drop(state);

    let cancel = CancelFlag::new();
    let port = FakeSlotPort::new();
    {
        let mut state = port.state();
        state.cancel = Some(cancel.clone());
        state.cancel_after_stage = true;
    }
    let outcome = run(&binding, &port, "cancel-stage", &cancel);
    assert_eq!(outcome, O::NotPublishedCancelled);
    let state = port.state();
    assert_eq!(
        state
            .commit_calls
            .iter()
            .map(|(_, name)| *name)
            .collect::<Vec<_>>(),
        ["stage", "discard"]
    );
    assert!(state.staged.is_none());
    assert_eq!(state.slot_inspect_calls, 0);
    drop(state);

    let cancel = CancelFlag::new();
    let port = FakeSlotPort::new();
    {
        let mut state = port.state();
        state.cancel = Some(cancel.clone());
        state.cancel_after_publish = true;
    }
    let outcome = run(&binding, &port, "cancel-publish", &cancel);
    assert_eq!(outcome, O::Unconfirmed);
    assert_eq!(outcome.title(), "Migration intent not confirmed");
    assert!(outcome.message().contains("may or may not exist"));
    assert_never_claims_no_marker(outcome);
    let state = port.state();
    assert_eq!(
        state
            .commit_calls
            .iter()
            .map(|(_, name)| *name)
            .collect::<Vec<_>>(),
        ["stage", "inspect", "publish"]
    );
    assert_eq!(state.slot_inspect_calls, 0);
}

#[test]
fn every_other_not_published_reason_maps_to_not_published_other() {
    let binding = binding();
    for reason in [
        RefusalReason::CandidateRejected,
        RefusalReason::PersistenceFailed,
        RefusalReason::TargetUnreadable,
        RefusalReason::TargetChanged,
        RefusalReason::LeaseLost,
        RefusalReason::UnsafeReplace,
    ] {
        let port = FakeSlotPort::new();
        port.state().stage = Some(StageOutcome::Failed(reason));
        let outcome = run(&binding, &port, "stage-fail", &CancelFlag::new());
        assert_eq!(outcome, O::NotPublishedOther, "reason {reason:?}");
        assert_eq!(
            outcome.message(),
            "The marker could not be recorded. This attempt did not create a marker."
        );
        assert_eq!(outcome.title(), "Migration intent not recorded");
        assert_eq!(port.commit_call_names(), ["stage"]);
        assert_eq!(port.state().slot_inspect_calls, 0);
    }

    let port = FakeSlotPort::new();
    port.state().inner_inspect = Some(InspectOutcome::Failed);
    let outcome = run(&binding, &port, "inspect-fail", &CancelFlag::new());
    assert_eq!(outcome, O::NotPublishedOther);
    assert_eq!(port.commit_call_names(), ["stage", "inspect", "discard"]);
    assert_eq!(port.state().slot_inspect_calls, 0);

    let port = FakeSlotPort::new();
    port.state().inner_inspect = Some(InspectOutcome::Observed(
        TargetObservation::Absent,
        LeaseObservation::Active(LeaseId("other".to_owned())),
    ));
    let outcome = run(&binding, &port, "lease-lost", &CancelFlag::new());
    assert_eq!(outcome, O::NotPublishedOther);
    assert_eq!(port.commit_call_names(), ["stage", "inspect", "discard"]);

    for refused in [
        RefusalReason::TargetChanged,
        RefusalReason::UnsafeReplace,
        RefusalReason::PersistenceFailed,
    ] {
        let port = FakeSlotPort::new();
        port.state().publish = Some(PublishOutcome::Refused(refused));
        let outcome = run(&binding, &port, "publish-refused", &CancelFlag::new());
        assert_eq!(outcome, O::NotPublishedOther, "publish {refused:?}");
        assert_eq!(port.commit_call_names(), ["stage", "inspect", "publish"]);
        assert_eq!(port.state().slot_inspect_calls, 0);
    }
}

#[test]
fn reconcile_outcomes_are_unconfirmed_without_post_inspect_or_retry() {
    type ReconcileCase = (fn(&FakeSlotPort), &'static [&'static str]);
    let binding = binding();
    let cases: [ReconcileCase; 4] = [
        (
            |port| port.state().publish = Some(PublishOutcome::Unknown),
            &["stage", "inspect", "publish"],
        ),
        (
            |port| port.state().sync = Some(SyncOutcome::Failed),
            &["stage", "inspect", "publish", "sync"],
        ),
        (
            |port| port.state().reads = [ReadBackOutcome::Failed].into(),
            &["stage", "inspect", "publish", "sync", "read_back"],
        ),
        (
            |port| {
                port.state().reads = [ReadBackOutcome::Observed(TargetObservation::Absent)].into()
            },
            &["stage", "inspect", "publish", "sync", "read_back"],
        ),
    ];
    for (configure, expected_calls) in cases {
        let port = FakeSlotPort::new();
        configure(&port);
        let outcome = run(&binding, &port, "reconcile", &CancelFlag::new());
        assert_eq!(outcome, O::Unconfirmed);
        assert_eq!(outcome.title(), "Migration intent not confirmed");
        assert!(outcome.message().contains("may or may not exist"));
        assert_never_claims_no_marker(outcome);
        let state = port.state();
        assert_eq!(
            state
                .commit_calls
                .iter()
                .map(|(_, name)| *name)
                .collect::<Vec<_>>(),
            expected_calls
        );
        assert_eq!(state.slot_inspect_calls, 0);
        assert_eq!(
            state
                .commit_calls
                .iter()
                .filter(|(_, n)| *n == "stage")
                .count(),
            1
        );
        assert_eq!(
            state
                .commit_calls
                .iter()
                .filter(|(_, n)| *n == "publish")
                .count(),
            1
        );
    }
}

#[test]
fn non_canonical_or_foreign_record_bytes_fail_closed_before_any_port_call() {
    let binding = binding();
    let foreign = other_binding();
    for bytes in [b"garbage".to_vec(), foreign.record_bytes()] {
        let port = FakeSlotPort::new();
        let outcome = record_migration_intent(
            &binding,
            binding.slot_request(),
            &bytes,
            id("malformed-input"),
            &port,
            &CancelFlag::new(),
        );
        assert_eq!(outcome, O::MalformedResult);
        assert_eq!(outcome.title(), "Migration intent not confirmed");
        assert_never_claims_no_marker(outcome);
        let state = port.state();
        assert_eq!(state.bind_calls, 0);
        assert_eq!(state.slot_inspect_calls, 0);
        assert!(state.commit_calls.is_empty());
        assert!(state.candidates.is_empty());
    }
}

#[test]
fn mismatched_request_slot_fails_closed_before_any_port_call() {
    let binding = binding();
    let foreign = other_binding();
    let request = foreign.slot_request().clone();
    assert_ne!(&request, binding.slot_request());
    let port = FakeSlotPort::new();
    let outcome = record_migration_intent(
        &binding,
        &request,
        &binding.record_bytes(),
        id("mismatched-request"),
        &port,
        &CancelFlag::new(),
    );
    assert_eq!(outcome, O::MalformedResult);
    assert_eq!(outcome.title(), "Migration intent not confirmed");
    assert_never_claims_no_marker(outcome);
    let state = port.state();
    assert_eq!(state.bind_calls, 0);
    assert_eq!(state.slot_inspect_calls, 0);
    assert!(state.commit_calls.is_empty());
    assert!(state.candidates.is_empty());
}

#[test]
fn outcome_titles_and_messages_follow_the_frozen_v2_boundaries() {
    let all = [
        O::Recorded,
        O::ExistingMatching,
        O::ExistingDifferent,
        O::ExistingInvalid,
        O::NotPublishedCancelled,
        O::NotPublishedOther,
        O::SlotBaseMissing,
        O::SlotBaseNotDirectory,
        O::SlotUnsafePath,
        O::SlotNotRegular,
        O::SlotOversized,
        O::SlotPermissionDenied,
        O::SlotUnsupported,
        O::SlotUnavailable,
        O::Unconfirmed,
        O::UnconfirmedChanged,
        O::WorkerFailed,
        O::MalformedResult,
        O::Busy,
        O::Stale,
        O::TicketExhausted,
        O::EpochExhausted,
    ];
    assert_eq!(all.len(), 22);
    for outcome in all {
        assert!(!outcome.message().is_empty());
        let expected_title = match outcome {
            O::Recorded => "Migration intent recorded",
            O::ExistingMatching => "Migration intent already recorded",
            O::Unconfirmed | O::UnconfirmedChanged | O::WorkerFailed | O::MalformedResult => {
                "Migration intent not confirmed"
            }
            _ => "Migration intent not recorded",
        };
        assert_eq!(outcome.title(), expected_title, "{outcome:?}");
        assert_eq!(outcome.is_recorded(), outcome == O::Recorded);
    }
    assert_ne!(O::ExistingMatching, O::Recorded);
    for uncertain in [
        O::Unconfirmed,
        O::UnconfirmedChanged,
        O::WorkerFailed,
        O::MalformedResult,
    ] {
        assert_eq!(uncertain.title(), "Migration intent not confirmed");
        assert_never_claims_no_marker(uncertain);
    }
    assert!(O::Unconfirmed.message().contains("may or may not exist"));
    assert!(O::WorkerFailed.message().contains("may or may not exist"));
    assert!(
        O::UnconfirmedChanged
            .message()
            .contains("changed after it was written")
    );
    assert!(O::MalformedResult.message().contains("malformed"));
    for existing in [
        O::ExistingMatching,
        O::ExistingDifferent,
        O::ExistingInvalid,
    ] {
        assert!(!existing.is_recorded());
        assert!(existing.message().contains("Nothing was overwritten"));
        assert_never_claims_no_marker(existing);
    }
    assert!(
        O::NotPublishedCancelled
            .message()
            .ends_with("This attempt did not create a marker.")
    );
    assert!(
        O::NotPublishedOther
            .message()
            .ends_with("This attempt did not create a marker.")
    );
    for slot in [
        O::SlotBaseMissing,
        O::SlotBaseNotDirectory,
        O::SlotUnsafePath,
        O::SlotNotRegular,
        O::SlotOversized,
        O::SlotPermissionDenied,
        O::SlotUnsupported,
        O::SlotUnavailable,
    ] {
        assert!(
            slot.message()
                .ends_with("No marker was created by this attempt.")
        );
        assert_eq!(slot.title(), "Migration intent not recorded");
    }
    for zero_write in [O::Busy, O::Stale, O::TicketExhausted, O::EpochExhausted] {
        assert!(
            zero_write
                .message()
                .to_ascii_lowercase()
                .contains("no marker was created")
        );
    }
}
