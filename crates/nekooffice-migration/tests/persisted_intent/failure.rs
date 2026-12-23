use super::fixture::{ScriptedPort, binding, candidate_present, fingerprint, id};
use nekooffice_migration::persisted_intent::{
    IntentPersistenceResult, ReconcileCause, ReconcileStep, ReconcileVerdict, RefusalReason,
    persist_intent,
};
use nekooffice_storage::{
    InspectOutcome, LeaseId, LeaseObservation, PublishOutcome, ReadBackOutcome, StageOutcome,
    SyncOutcome, TargetIdentity, TargetObservation,
};

fn assert_not_published(result: IntentPersistenceResult, expected: RefusalReason) {
    match result {
        IntentPersistenceResult::NotPublished(reason) => assert_eq!(reason, expected),
        other => panic!("expected not-published {expected:?}, got {other:?}"),
    }
}

#[test]
fn failed_stage_and_inspect_never_return_a_receipt_and_preserve_reasons() {
    for reason in [
        RefusalReason::CandidateRejected,
        RefusalReason::PersistenceFailed,
    ] {
        let mut port = ScriptedPort::success();
        port.stage = Some(StageOutcome::Failed(reason));
        assert_not_published(
            persist_intent(binding(), id("stage"), &mut port, || false),
            reason,
        );
        assert_eq!(port.call_names(), ["stage"]);
    }
    for (observation, reason) in [
        (InspectOutcome::Failed, RefusalReason::TargetUnreadable),
        (
            InspectOutcome::Observed(
                TargetObservation::Absent,
                LeaseObservation::Active(LeaseId("other".into())),
            ),
            RefusalReason::LeaseLost,
        ),
    ] {
        let mut port = ScriptedPort::success();
        port.inspect = Some(observation);
        assert_not_published(
            persist_intent(binding(), id("inspect"), &mut port, || false),
            reason,
        );
        assert_eq!(port.call_names(), ["stage", "inspect", "discard"]);
    }
}

#[test]
fn existing_record_requires_external_reconciliation_without_an_owned_ticket() {
    for present_during_inspect in [true, false] {
        let mut port = ScriptedPort::success();
        if present_during_inspect {
            port.inspect = Some(InspectOutcome::Observed(
                TargetObservation::Present(TargetIdentity("existing".into()), fingerprint()),
                LeaseObservation::None,
            ));
        } else {
            port.publish = Some(PublishOutcome::Refused(RefusalReason::AlreadyExists));
        }
        let attempt = id("exists");
        match persist_intent(binding(), attempt.clone(), &mut port, || false) {
            IntentPersistenceResult::ExternalReconciliationRequired { attempt_id } => {
                assert_eq!(attempt_id, attempt)
            }
            other => panic!("existing record must not grant another receipt: {other:?}"),
        }
        assert_eq!(
            port.call_names(),
            if present_during_inspect {
                vec!["stage", "inspect", "discard"]
            } else {
                vec!["stage", "inspect", "publish"]
            }
        );
    }
}

#[test]
fn refused_publish_preserves_each_non_existing_reason_without_retry() {
    for reason in [
        RefusalReason::UnsafeReplace,
        RefusalReason::TargetChanged,
        RefusalReason::PersistenceFailed,
    ] {
        let mut port = ScriptedPort::success();
        port.publish = Some(PublishOutcome::Refused(reason));
        assert_not_published(
            persist_intent(binding(), id("refused"), &mut port, || false),
            reason,
        );
        assert_eq!(port.call_names(), ["stage", "inspect", "publish"]);
    }
}

#[test]
fn publish_unknown_sync_failure_and_readback_failure_or_mismatch_stay_uncertain() {
    for (phase, cause, expected) in [
        (
            0,
            ReconcileCause::PublishUnknown,
            vec!["stage", "inspect", "publish"],
        ),
        (
            1,
            ReconcileCause::SyncFailed,
            vec!["stage", "inspect", "publish", "sync"],
        ),
        (
            2,
            ReconcileCause::ReadBackFailed,
            vec!["stage", "inspect", "publish", "sync", "read_back"],
        ),
        (
            3,
            ReconcileCause::ReadBackMismatch,
            vec!["stage", "inspect", "publish", "sync", "read_back"],
        ),
    ] {
        let mut port = ScriptedPort::success();
        match phase {
            0 => port.publish = Some(PublishOutcome::Unknown),
            1 => port.sync = Some(SyncOutcome::Failed),
            2 => port.reads = [ReadBackOutcome::Failed].into(),
            _ => port.reads = [ReadBackOutcome::Observed(TargetObservation::Absent)].into(),
        }
        let original = binding();
        let attempt = id("uncertain");
        match persist_intent(original.clone(), attempt.clone(), &mut port, || false) {
            IntentPersistenceResult::ReconciliationRequired(reconciliation) => {
                assert_eq!(reconciliation.binding(), &original);
                assert_eq!(reconciliation.ticket().attempt(), &attempt);
                assert_eq!(reconciliation.ticket().cause(), cause);
                assert_eq!(reconciliation.ticket().verdict(), None);
            }
            other => panic!("{cause:?} must not return a receipt: {other:?}"),
        }
        assert_eq!(port.call_names(), expected);
    }
}

#[test]
fn cancellation_before_publish_aborts_but_after_publish_is_reconciliation_only() {
    for cancel_on in 1..=5 {
        let mut port = ScriptedPort::success();
        let mut polls = 0;
        let result = persist_intent(binding(), id("cancel"), &mut port, || {
            polls += 1;
            polls == cancel_on
        });
        if cancel_on < 4 {
            assert_not_published(result, RefusalReason::Cancelled);
            let expected = match cancel_on {
                1 => vec![],
                2 => vec!["stage", "discard"],
                _ => vec!["stage", "inspect", "discard"],
            };
            assert_eq!(port.call_names(), expected);
        } else {
            let IntentPersistenceResult::ReconciliationRequired(reconciliation) = result else {
                panic!("post-publish cancel must reconcile");
            };
            assert_eq!(
                reconciliation.ticket().cause(),
                ReconcileCause::CancelledAfterPublish
            );
            assert!(!port.call_names().contains(&"discard"));
            assert_eq!(
                port.call_names(),
                if cancel_on == 4 {
                    vec!["stage", "inspect", "publish"]
                } else {
                    vec!["stage", "inspect", "publish", "sync"]
                }
            );
        }
        assert_eq!(polls, cancel_on);
    }
    let mut port = ScriptedPort::success();
    let mut polls = 0;
    let result = persist_intent(binding(), id("terminal"), &mut port, || {
        polls += 1;
        polls == 6
    });
    assert!(matches!(result, IntentPersistenceResult::Persisted(_)));
    assert_eq!(polls, 5, "terminal read-back stops cancellation polling");
}

#[test]
fn reconciliation_reads_only_and_never_upgrades_matching_bytes_into_a_receipt() {
    for (read, expected) in [
        (candidate_present(), ReconcileVerdict::CandidatePresent),
        (
            ReadBackOutcome::Observed(TargetObservation::Absent),
            ReconcileVerdict::BaselinePresent,
        ),
        (
            ReadBackOutcome::Observed(TargetObservation::Present(
                TargetIdentity("new".into()),
                nekooffice_storage::Fingerprint("other-content".into()),
            )),
            ReconcileVerdict::Diverged,
        ),
    ] {
        let mut port = ScriptedPort::success();
        port.publish = Some(PublishOutcome::Unknown);
        port.reads = [ReadBackOutcome::Failed, read].into();
        let attempt = id("read-only");
        let IntentPersistenceResult::ReconciliationRequired(mut reconciliation) =
            persist_intent(binding(), attempt.clone(), &mut port, || false)
        else {
            panic!("unknown must reconcile");
        };
        assert_eq!(
            reconciliation.reconcile_once(&mut port),
            ReconcileStep::RetryRead
        );
        assert_eq!(reconciliation.ticket().verdict(), None);
        assert_eq!(
            reconciliation.reconcile_once(&mut port),
            ReconcileStep::Decided(expected)
        );
        assert_eq!(reconciliation.ticket().verdict(), Some(expected));
        assert_eq!(
            reconciliation.reconcile_once(&mut port),
            ReconcileStep::Ignored
        );
        assert_eq!(
            port.call_names(),
            ["stage", "inspect", "publish", "read_back", "read_back"]
        );
        assert!(port.calls.iter().all(|(seen, _)| seen == &attempt));
    }
}
