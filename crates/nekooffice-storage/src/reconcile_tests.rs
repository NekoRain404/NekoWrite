use crate::ReconcileVerdict::{BaselinePresent, CandidatePresent, Diverged, Indeterminate};
use crate::commit_tests::{Ins, Port, Pub, Sy, aid, base, drive, fp, obs, req, tid};
use crate::{
    Baseline, CommitAttempt, CommitOutcome, LeaseObservation, ReadBackOutcome, ReconcileCause,
    ReconcileStep, ReconcileTicket, ReconcileVerdict, TargetObservation,
};

fn ticket(attempt: &CommitAttempt) -> &ReconcileTicket {
    match attempt.outcome() {
        Some(CommitOutcome::Reconcile(ticket)) => ticket,
        other => panic!("expected reconcile outcome, got {other:?}"),
    }
}
fn verdict(attempt: &CommitAttempt) -> Option<ReconcileVerdict> {
    ticket(attempt).verdict()
}
fn seen(name: &str) -> ReadBackOutcome {
    ReadBackOutcome::Observed(obs(name))
}
fn reconciling(name: &str, baseline: Baseline, setup: impl FnOnce(&mut Port)) -> CommitAttempt {
    let mut port = Port::existing();
    port.inspect = Ins::Seen(
        match &baseline {
            Baseline::Absent => TargetObservation::Absent,
            Baseline::Existing(identity, fingerprint) => {
                TargetObservation::Present(identity.clone(), fingerprint.clone())
            }
        },
        LeaseObservation::None,
    );
    setup(&mut port);
    let mut attempt = CommitAttempt::begin(req(name, baseline, None));
    drive(&mut attempt, &mut port);
    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Reconcile(_))
    ));
    attempt
}
fn decided(
    attempt: &mut CommitAttempt,
    name: &str,
    outcome: ReadBackOutcome,
    expected: ReconcileVerdict,
) {
    let step = attempt.observe_reconciliation(&aid(name), outcome);
    assert_eq!(step, ReconcileStep::Decided(expected));
}

#[test]
fn reconcile_ticket_classifies_readback_observations_and_ignores_duplicates() {
    let mut t = reconciling("a", base(), |port| port.publish = Pub::Unknown);
    let ignored_step = t.observe_reconciliation(&aid("other"), seen("cand-v1"));
    assert_eq!(ignored_step, ReconcileStep::Ignored);
    assert_eq!(verdict(&t), None);
    let retry = t.observe_reconciliation(&aid("a"), ReadBackOutcome::Failed);
    assert_eq!(retry, ReconcileStep::RetryRead);
    assert_eq!(verdict(&t), None);
    decided(&mut t, "a", seen("base-v1"), BaselinePresent);
    assert_eq!(verdict(&t), Some(BaselinePresent));
    let dup = t.observe_reconciliation(&aid("a"), seen("cand-v1"));
    assert_eq!(dup, ReconcileStep::Ignored);
    assert_eq!(verdict(&t), Some(BaselinePresent));

    let mut candidate = reconciling("b", base(), |port| port.publish = Pub::Unknown);
    decided(&mut candidate, "b", seen("cand-v1"), CandidatePresent);
    let mut diverged = reconciling("c", base(), |port| port.publish = Pub::Unknown);
    decided(&mut diverged, "c", seen("third"), Diverged);
    let mut deleted = reconciling("deleted", base(), |port| port.publish = Pub::Unknown);
    let gone = ReadBackOutcome::Observed(TargetObservation::Absent);
    decided(&mut deleted, "deleted", gone, Diverged);
    let mut replaced = reconciling("d", base(), |port| port.publish = Pub::Unknown);
    let other_id = TargetObservation::Present(tid("target-2"), fp("base-v1"));
    decided(
        &mut replaced,
        "d",
        ReadBackOutcome::Observed(other_id),
        Diverged,
    );
}

#[test]
fn identical_candidate_and_baseline_fingerprint_split_on_identity() {
    let same = Baseline::Existing(tid("target-1"), fp("cand-v1"));
    let mut same_id = reconciling("same", same.clone(), |port| port.publish = Pub::Unknown);
    decided(&mut same_id, "same", seen("cand-v1"), Indeterminate);
    assert_eq!(verdict(&same_id), Some(Indeterminate));
    let late = same_id.observe_reconciliation(&aid("same"), seen("cand-v1"));
    assert_eq!(late, ReconcileStep::Ignored);

    let changed = Baseline::Existing(tid("target-1"), fp("cand-v1"));
    let mut changed_id = reconciling("changed", changed, |port| port.publish = Pub::Unknown);
    let observed =
        ReadBackOutcome::Observed(TargetObservation::Present(tid("target-2"), fp("cand-v1")));
    decided(&mut changed_id, "changed", observed, Diverged);
    assert_eq!(verdict(&changed_id), Some(Diverged));
}

#[test]
fn candidate_under_new_identity_is_candidate_present() {
    let mut moved = reconciling("moved", base(), |port| port.publish = Pub::Unknown);
    let observed =
        ReadBackOutcome::Observed(TargetObservation::Present(tid("target-2"), fp("cand-v1")));
    decided(&mut moved, "moved", observed, CandidatePresent);
    assert_eq!(verdict(&moved), Some(CandidatePresent));
}

#[test]
fn reconcile_ticket_handles_create_baseline() {
    let mut absent = reconciling("create-a", Baseline::Absent, |port| {
        port.publish = Pub::Unknown;
    });
    let gone = ReadBackOutcome::Observed(TargetObservation::Absent);
    decided(&mut absent, "create-a", gone, BaselinePresent);
    let mut created = reconciling("create-b", Baseline::Absent, |port| {
        port.publish = Pub::Unknown;
    });
    decided(&mut created, "create-b", seen("cand-v1"), CandidatePresent);
    let mut foreign = reconciling("create-c", Baseline::Absent, |port| {
        port.publish = Pub::Unknown;
    });
    decided(&mut foreign, "create-c", seen("other"), Diverged);
}

#[test]
fn stale_reconcile_ticket_events_cannot_resolve_or_pollute_another_attempt() {
    let mut old = reconciling("old", base(), |port| port.publish = Pub::Unknown);
    let mut new = reconciling("new", base(), |port| port.publish = Pub::Unknown);
    let stale = new.observe_reconciliation(&aid("old"), seen("base-v1"));
    assert_eq!(stale, ReconcileStep::Ignored);
    assert_eq!(verdict(&new), None);
    decided(&mut new, "new", seen("cand-v1"), CandidatePresent);
    decided(&mut old, "old", seen("base-v1"), BaselinePresent);
    assert_eq!(verdict(&new), Some(CandidatePresent));
    assert_eq!(verdict(&old), Some(BaselinePresent));
}

#[test]
fn failed_sync_ticket_readback_is_content_only_and_never_success() {
    let mut attempt = reconciling("sync", base(), |port| port.sync = Sy::Fail);
    assert_eq!(ticket(&attempt).cause(), ReconcileCause::SyncFailed);
    let step = attempt.observe_reconciliation(&aid("sync"), seen("cand-v1"));
    assert_eq!(step, ReconcileStep::Decided(CandidatePresent));
    assert_eq!(verdict(&attempt), Some(CandidatePresent));
    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Reconcile(_))
    ));
}

#[test]
fn observe_reconciliation_ignores_in_flight_committed_and_not_published_attempts() {
    let mut pending = CommitAttempt::begin(req("pending", base(), None));
    let step = pending.observe_reconciliation(&aid("pending"), seen("cand-v1"));
    assert_eq!(step, ReconcileStep::Ignored);
    assert_eq!(pending.outcome(), None);

    let mut port = Port::existing();
    let mut done = CommitAttempt::begin(req("done", base(), None));
    drive(&mut done, &mut port);
    let step = done.observe_reconciliation(&aid("done"), seen("base-v1"));
    assert_eq!(step, ReconcileStep::Ignored);
    assert!(matches!(done.outcome(), Some(CommitOutcome::Committed(_))));

    let mut refused_port = Port::existing();
    refused_port.inspect = Ins::Seen(TargetObservation::Absent, LeaseObservation::None);
    let mut refused = CommitAttempt::begin(req("refused", base(), None));
    drive(&mut refused, &mut refused_port);
    let step = refused.observe_reconciliation(&aid("refused"), seen("cand-v1"));
    assert_eq!(step, ReconcileStep::Ignored);
    assert!(matches!(
        refused.outcome(),
        Some(CommitOutcome::NotPublished(_))
    ));
}

#[test]
fn wrong_attempt_read_failure_is_ignored_and_leaves_ticket_open() {
    let mut t = reconciling("a", base(), |port| port.publish = Pub::Unknown);
    let step = t.observe_reconciliation(&aid("wrong"), ReadBackOutcome::Failed);
    assert_eq!(step, ReconcileStep::Ignored);
    assert_eq!(verdict(&t), None);
    let retry = t.observe_reconciliation(&aid("a"), ReadBackOutcome::Failed);
    assert_eq!(retry, ReconcileStep::RetryRead);
    assert_eq!(verdict(&t), None);
}

#[test]
fn reconciliation_observations_update_attempt_owned_ticket_in_place() {
    let mut attempt = reconciling("owned", base(), |port| port.publish = Pub::Unknown);
    assert_eq!(verdict(&attempt), None);
    let step = attempt.observe_reconciliation(&aid("owned"), seen("cand-v1"));
    assert_eq!(step, ReconcileStep::Decided(CandidatePresent));
    assert_eq!(verdict(&attempt), Some(CandidatePresent));
    assert_eq!(ticket(&attempt).cause(), ReconcileCause::PublishUnknown);
}
