mod execution;

use crate::{
    AttemptId, Baseline, Candidate, CommitAttempt, CommitCommand, CommitEvent, CommitEventKind,
    CommitOutcome, CommitPort, CommitRequest, EventDisposition, Fingerprint, InspectOutcome,
    LeaseId, LeaseObservation, PublishGuard, PublishOutcome, ReadBackOutcome, ReconcileCause,
    ReconcileTicket, RefusalReason, StageOutcome, Staged, SyncOutcome, TargetIdentity,
    TargetObservation,
};

pub(crate) fn aid(s: &str) -> AttemptId {
    AttemptId(s.into())
}
pub(crate) fn fp(s: &str) -> Fingerprint {
    Fingerprint(s.into())
}
pub(crate) fn tid(s: &str) -> TargetIdentity {
    TargetIdentity(s.into())
}
fn lid(s: &str) -> LeaseId {
    LeaseId(s.into())
}
pub(crate) fn base() -> Baseline {
    Baseline::Existing(tid("target-1"), fp("base-v1"))
}
pub(crate) fn obs(name: &str) -> TargetObservation {
    TargetObservation::Present(tid("target-1"), fp(name))
}
pub(crate) fn req(name: &str, baseline: Baseline, lease: Option<LeaseId>) -> CommitRequest {
    CommitRequest {
        attempt: aid(name),
        baseline,
        lease,
        candidate: Candidate(b"new bytes".to_vec()),
    }
}

#[derive(Clone)]
enum St {
    Ok(&'static str),
    Fail(RefusalReason),
}
#[derive(Clone)]
pub(crate) enum Ins {
    Seen(TargetObservation, LeaseObservation),
    Fail,
}
#[derive(Clone, Copy)]
pub(crate) enum Pub {
    Ok,
    Refused(RefusalReason),
    Unknown,
}
#[derive(Clone, Copy)]
pub(crate) enum Sy {
    Ok,
    Fail,
}
#[derive(Clone)]
enum Rb {
    Seen(TargetObservation),
    Fail,
}

#[derive(Debug, PartialEq, Eq)]
struct Call {
    kind: &'static str,
    attempt: String,
    guard: Option<PublishGuard>,
    bytes: Option<Vec<u8>>,
}

pub(crate) struct Port {
    calls: Vec<Call>,
    stage: St,
    pub(crate) inspect: Ins,
    pub(crate) publish: Pub,
    pub(crate) sync: Sy,
    read_back: Rb,
}

impl Port {
    pub(crate) fn existing() -> Self {
        Self {
            calls: Vec::new(),
            stage: St::Ok("cand-v1"),
            inspect: Ins::Seen(obs("base-v1"), LeaseObservation::None),
            publish: Pub::Ok,
            sync: Sy::Ok,
            read_back: Rb::Seen(obs("cand-v1")),
        }
    }
    fn create() -> Self {
        Self {
            inspect: Ins::Seen(TargetObservation::Absent, LeaseObservation::None),
            ..Self::existing()
        }
    }
    fn record(&mut self, kind: &'static str, attempt: &AttemptId) {
        self.calls.push(Call {
            kind,
            attempt: attempt.0.clone(),
            guard: None,
            bytes: None,
        });
    }
    fn kinds(&self) -> Vec<&'static str> {
        self.calls.iter().map(|call| call.kind).collect()
    }
    fn publishes(&self) -> usize {
        self.calls
            .iter()
            .filter(|call| call.kind == "publish")
            .count()
    }
    fn guard(&self) -> &PublishGuard {
        self.calls
            .iter()
            .find_map(|call| call.guard.as_ref())
            .unwrap_or_else(|| panic!("no publish call recorded"))
    }
}

impl CommitPort for Port {
    fn stage(&mut self, attempt: &AttemptId, candidate: &Candidate) -> StageOutcome {
        self.calls.push(Call {
            kind: "stage",
            attempt: attempt.0.clone(),
            guard: None,
            bytes: Some(candidate.0.clone()),
        });
        match self.stage {
            St::Ok(name) => StageOutcome::Persisted(fp(name)),
            St::Fail(reason) => StageOutcome::Failed(reason),
        }
    }
    fn inspect(&mut self, attempt: &AttemptId) -> InspectOutcome {
        self.record("inspect", attempt);
        match &self.inspect {
            Ins::Seen(target, lease) => InspectOutcome::Observed(target.clone(), lease.clone()),
            Ins::Fail => InspectOutcome::Failed,
        }
    }
    fn publish(&mut self, attempt: &AttemptId, _: Staged, guard: &PublishGuard) -> PublishOutcome {
        self.calls.push(Call {
            kind: "publish",
            attempt: attempt.0.clone(),
            guard: Some(guard.clone()),
            bytes: None,
        });
        match self.publish {
            Pub::Ok => PublishOutcome::Published,
            Pub::Refused(reason) => PublishOutcome::Refused(reason),
            Pub::Unknown => PublishOutcome::Unknown,
        }
    }
    fn sync_after_publish(&mut self, attempt: &AttemptId) -> SyncOutcome {
        self.record("sync", attempt);
        match self.sync {
            Sy::Ok => SyncOutcome::Confirmed,
            Sy::Fail => SyncOutcome::Failed,
        }
    }
    fn read_back(&mut self, attempt: &AttemptId) -> ReadBackOutcome {
        self.record("read_back", attempt);
        match &self.read_back {
            Rb::Seen(target) => ReadBackOutcome::Observed(target.clone()),
            Rb::Fail => ReadBackOutcome::Failed,
        }
    }
    fn discard(&mut self, attempt: &AttemptId, _: Staged) {
        self.record("discard", attempt);
    }
}

fn ev(attempt: &AttemptId, kind: CommitEventKind) -> CommitEvent {
    CommitEvent {
        attempt: attempt.clone(),
        kind,
    }
}
fn stage_ok(attempt: &AttemptId, name: &str) -> CommitEvent {
    ev(
        attempt,
        CommitEventKind::Stage(StageOutcome::Persisted(fp(name))),
    )
}
fn inspect_ok(
    attempt: &AttemptId,
    target: TargetObservation,
    lease: LeaseObservation,
) -> CommitEvent {
    ev(
        attempt,
        CommitEventKind::Inspect(InspectOutcome::Observed(target, lease)),
    )
}
fn pub_ev(attempt: &AttemptId, outcome: PublishOutcome) -> CommitEvent {
    ev(attempt, CommitEventKind::Publish(outcome))
}
fn sync_ev(attempt: &AttemptId, outcome: SyncOutcome) -> CommitEvent {
    ev(attempt, CommitEventKind::Sync(outcome))
}
fn rb_ev(attempt: &AttemptId, outcome: ReadBackOutcome) -> CommitEvent {
    ev(attempt, CommitEventKind::ReadBack(outcome))
}
fn cancel_ev(attempt: &AttemptId) -> CommitEvent {
    ev(attempt, CommitEventKind::Cancel)
}
fn ok(attempt: &mut CommitAttempt, event: CommitEvent) {
    assert_eq!(attempt.apply(event), EventDisposition::Applied);
}
fn ignored(attempt: &mut CommitAttempt, event: CommitEvent) {
    assert_eq!(attempt.apply(event), EventDisposition::IgnoredUnexpected);
}
fn wrong(attempt: &mut CommitAttempt, event: CommitEvent) {
    assert_eq!(attempt.apply(event), EventDisposition::IgnoredWrongAttempt);
}
fn take(attempt: &mut CommitAttempt) -> CommitCommand {
    attempt
        .next_command()
        .unwrap_or_else(|| panic!("expected a commit command"))
}
fn np(attempt: &CommitAttempt, reason: RefusalReason) {
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::NotPublished(reason))
    );
}
fn committed(attempt: &CommitAttempt) {
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::Committed(fp("cand-v1")))
    );
}
fn ticket(attempt: &CommitAttempt) -> &ReconcileTicket {
    match attempt.outcome() {
        Some(CommitOutcome::Reconcile(ticket)) => ticket,
        other => panic!("expected reconcile outcome, got {other:?}"),
    }
}
pub(crate) fn drive(attempt: &mut CommitAttempt, port: &mut Port) {
    while let Some(command) = attempt.next_command() {
        let id = attempt.attempt_id().clone();
        match command {
            CommitCommand::Stage { candidate } => {
                let outcome = port.stage(&id, &candidate);
                ok(attempt, ev(&id, CommitEventKind::Stage(outcome)));
            }
            CommitCommand::Inspect => {
                let outcome = port.inspect(&id);
                ok(attempt, ev(&id, CommitEventKind::Inspect(outcome)));
            }
            CommitCommand::Publish { staged, guard } => {
                let outcome = port.publish(&id, staged, &guard);
                ok(attempt, ev(&id, CommitEventKind::Publish(outcome)));
            }
            CommitCommand::Sync => {
                let outcome = port.sync_after_publish(&id);
                ok(attempt, ev(&id, CommitEventKind::Sync(outcome)));
            }
            CommitCommand::ReadBack => {
                let outcome = port.read_back(&id);
                ok(attempt, ev(&id, CommitEventKind::ReadBack(outcome)));
            }
            CommitCommand::Discard { staged } => port.discard(&id, staged),
        }
    }
}
fn staged(name: &str) -> CommitAttempt {
    let mut attempt = CommitAttempt::begin(req(name, base(), None));
    assert!(matches!(take(&mut attempt), CommitCommand::Stage { .. }));
    let id = attempt.attempt_id().clone();
    ok(&mut attempt, stage_ok(&id, "cand-v1"));
    attempt
}
fn ready_publish(name: &str) -> CommitAttempt {
    let mut attempt = staged(name);
    assert!(matches!(take(&mut attempt), CommitCommand::Inspect));
    let id = attempt.attempt_id().clone();
    ok(
        &mut attempt,
        inspect_ok(&id, obs("base-v1"), LeaseObservation::None),
    );
    attempt
}
fn assert_refusal(baseline: Baseline, lease: Option<LeaseId>, inspect: Ins, reason: RefusalReason) {
    let mut port = if matches!(baseline, Baseline::Absent) {
        Port::create()
    } else {
        Port::existing()
    };
    port.inspect = inspect;
    let mut attempt = CommitAttempt::begin(req("a", baseline, lease));
    drive(&mut attempt, &mut port);
    assert_eq!(port.kinds(), ["stage", "inspect", "discard"]);
    np(&attempt, reason);
    assert_eq!(port.publishes(), 0);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn replace_commit_orders_stage_inspect_publish_sync_readback() {
    let mut port = Port::existing();
    port.inspect = Ins::Seen(obs("base-v1"), LeaseObservation::Active(lid("lease-1")));
    let mut attempt = CommitAttempt::begin(req("attempt-1", base(), Some(lid("lease-1"))));
    drive(&mut attempt, &mut port);
    assert_eq!(
        port.kinds(),
        ["stage", "inspect", "publish", "sync", "read_back"]
    );
    let guard = port.guard();
    assert_eq!(guard.baseline, base());
    assert_eq!(guard.lease, Some(lid("lease-1")));
    assert!(port.calls.iter().all(|call| call.attempt == "attempt-1"));
    assert_eq!(
        port.calls.first().and_then(|call| call.bytes.as_deref()),
        Some(&b"new bytes"[..])
    );
    committed(&attempt);
    assert_eq!(port.publishes(), 1);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn create_commit_guards_absent_baseline_and_requires_absent_target() {
    let mut port = Port::create();
    let mut attempt = CommitAttempt::begin(req("create-1", Baseline::Absent, None));
    drive(&mut attempt, &mut port);
    let guard = port.guard();
    assert_eq!(guard.baseline, Baseline::Absent);
    assert_eq!(guard.lease, None);
    assert_eq!(
        port.kinds(),
        ["stage", "inspect", "publish", "sync", "read_back"]
    );
    committed(&attempt);
}

#[test]
fn stage_failure_stops_before_inspect_or_publish() {
    for reason in [
        RefusalReason::CandidateRejected,
        RefusalReason::PersistenceFailed,
    ] {
        let mut port = Port::existing();
        port.stage = St::Fail(reason);
        let mut attempt = CommitAttempt::begin(req("a", base(), None));
        drive(&mut attempt, &mut port);
        assert_eq!(port.kinds(), ["stage"]);
        np(&attempt, reason);
        assert_eq!(port.publishes(), 0);
        assert_eq!(attempt.next_command(), None);
    }
}

#[test]
fn inspect_detects_changed_target_absence_create_collision_and_unreadable() {
    assert_refusal(
        base(),
        None,
        Ins::Seen(obs("other"), LeaseObservation::None),
        RefusalReason::TargetChanged,
    );
    let other_id = TargetObservation::Present(tid("target-2"), fp("base-v1"));
    assert_refusal(
        base(),
        None,
        Ins::Seen(other_id, LeaseObservation::None),
        RefusalReason::TargetChanged,
    );
    assert_refusal(
        base(),
        None,
        Ins::Seen(TargetObservation::Absent, LeaseObservation::None),
        RefusalReason::TargetChanged,
    );
    assert_refusal(
        Baseline::Absent,
        None,
        Ins::Seen(obs("base-v1"), LeaseObservation::None),
        RefusalReason::AlreadyExists,
    );
    assert_refusal(base(), None, Ins::Fail, RefusalReason::TargetUnreadable);
}

#[test]
fn lease_loss_expiry_or_foreign_lease_refuses_before_publish() {
    let cases = [
        (
            Some(lid("lease-1")),
            LeaseObservation::Expired(lid("lease-1")),
        ),
        (Some(lid("lease-1")), LeaseObservation::None),
        (Some(lid("lease-1")), LeaseObservation::Active(lid("other"))),
        (None, LeaseObservation::Active(lid("other"))),
        (None, LeaseObservation::Expired(lid("old"))),
    ];
    for (expected, observed) in cases {
        assert_refusal(
            base(),
            expected,
            Ins::Seen(obs("base-v1"), observed),
            RefusalReason::LeaseLost,
        );
    }
}

#[test]
fn publish_refusal_is_not_published_without_retry() {
    let mut port = Port::existing();
    port.publish = Pub::Refused(RefusalReason::UnsafeReplace);
    let mut attempt = CommitAttempt::begin(req("a", base(), None));
    drive(&mut attempt, &mut port);
    assert_eq!(port.kinds(), ["stage", "inspect", "publish"]);
    np(&attempt, RefusalReason::UnsafeReplace);
    assert_eq!(port.publishes(), 1);
    assert_eq!(attempt.next_command(), None);

    let mut port = Port::create();
    port.publish = Pub::Refused(RefusalReason::AlreadyExists);
    let mut attempt = CommitAttempt::begin(req("b", Baseline::Absent, None));
    drive(&mut attempt, &mut port);
    np(&attempt, RefusalReason::AlreadyExists);
    assert_eq!(port.publishes(), 1);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn unknown_publish_enters_reconcile_without_success_or_retry() {
    let mut port = Port::existing();
    port.publish = Pub::Unknown;
    let mut attempt = CommitAttempt::begin(req("a", base(), None));
    drive(&mut attempt, &mut port);
    assert_eq!(port.kinds(), ["stage", "inspect", "publish"]);
    assert_eq!(port.publishes(), 1);
    assert_eq!(attempt.next_command(), None);
    let ticket = ticket(&attempt);
    assert_eq!(ticket.cause(), ReconcileCause::PublishUnknown);
    assert_eq!(ticket.attempt(), &aid("a"));
    assert_eq!(ticket.baseline(), &base());
    assert_eq!(ticket.candidate(), &fp("cand-v1"));
    assert_eq!(ticket.verdict(), None);
}

#[test]
fn post_publish_sync_failure_requires_reconciliation_not_success() {
    let mut port = Port::existing();
    port.sync = Sy::Fail;
    let mut attempt = CommitAttempt::begin(req("a", base(), None));
    drive(&mut attempt, &mut port);
    assert_eq!(port.kinds(), ["stage", "inspect", "publish", "sync"]);
    assert_eq!(port.publishes(), 1);
    assert_eq!(attempt.next_command(), None);
    assert_eq!(ticket(&attempt).cause(), ReconcileCause::SyncFailed);
}

#[test]
fn readback_failure_or_mismatch_requires_reconciliation_not_success() {
    for (spec, cause) in [
        (Rb::Fail, ReconcileCause::ReadBackFailed),
        (Rb::Seen(obs("other")), ReconcileCause::ReadBackMismatch),
        (
            Rb::Seen(TargetObservation::Absent),
            ReconcileCause::ReadBackMismatch,
        ),
    ] {
        let mut port = Port::existing();
        port.read_back = spec;
        let mut attempt = CommitAttempt::begin(req("a", base(), None));
        drive(&mut attempt, &mut port);
        assert_eq!(
            port.kinds(),
            ["stage", "inspect", "publish", "sync", "read_back"]
        );
        assert_eq!(port.publishes(), 1);
        assert_eq!(attempt.next_command(), None);
        assert_eq!(ticket(&attempt).cause(), cause);
    }
}

#[test]
fn cancel_before_stage_issues_no_commands() {
    let mut attempt = CommitAttempt::begin(req("a", base(), None));
    let id = attempt.attempt_id().clone();
    ok(&mut attempt, cancel_ev(&id));
    np(&attempt, RefusalReason::Cancelled);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn cancel_after_stage_result_discards_without_inspect_or_publish() {
    let mut attempt = staged("a");
    let id = attempt.attempt_id().clone();
    ok(&mut attempt, cancel_ev(&id));
    assert!(matches!(take(&mut attempt), CommitCommand::Discard { .. }));
    np(&attempt, RefusalReason::Cancelled);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn cancel_while_staging_waits_for_stage_result_and_discards_it() {
    let mut attempt = CommitAttempt::begin(req("a", base(), None));
    assert!(matches!(take(&mut attempt), CommitCommand::Stage { .. }));
    let id = attempt.attempt_id().clone();
    ok(&mut attempt, cancel_ev(&id));
    assert_eq!(attempt.outcome(), None);
    assert_eq!(attempt.next_command(), None);
    ok(&mut attempt, stage_ok(&id, "cand-v1"));
    assert!(matches!(take(&mut attempt), CommitCommand::Discard { .. }));
    np(&attempt, RefusalReason::Cancelled);

    let mut failed = CommitAttempt::begin(req("b", base(), None));
    assert!(matches!(take(&mut failed), CommitCommand::Stage { .. }));
    let id = failed.attempt_id().clone();
    ok(&mut failed, cancel_ev(&id));
    let stage_failed = ev(
        &id,
        CommitEventKind::Stage(StageOutcome::Failed(RefusalReason::PersistenceFailed)),
    );
    ok(&mut failed, stage_failed);
    np(&failed, RefusalReason::Cancelled);
    assert_eq!(failed.next_command(), None);
}

#[test]
fn cancel_while_inspecting_discards_and_ignores_late_result() {
    let mut attempt = staged("a");
    assert!(matches!(take(&mut attempt), CommitCommand::Inspect));
    let id = attempt.attempt_id().clone();
    ok(&mut attempt, cancel_ev(&id));
    ignored(
        &mut attempt,
        inspect_ok(&id, obs("base-v1"), LeaseObservation::None),
    );
    assert!(matches!(take(&mut attempt), CommitCommand::Discard { .. }));
    np(&attempt, RefusalReason::Cancelled);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn cancel_before_publish_command_discards_without_publishing() {
    let mut attempt = ready_publish("a");
    let id = attempt.attempt_id().clone();
    ok(&mut attempt, cancel_ev(&id));
    assert!(matches!(take(&mut attempt), CommitCommand::Discard { .. }));
    np(&attempt, RefusalReason::Cancelled);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn cancel_after_publish_issued_is_reconciliation_not_failure_or_retry() {
    let mut attempt = ready_publish("a");
    let id = attempt.attempt_id().clone();
    assert!(matches!(take(&mut attempt), CommitCommand::Publish { .. }));
    ok(&mut attempt, cancel_ev(&id));
    let ticket = ticket(&attempt);
    assert_eq!(ticket.cause(), ReconcileCause::CancelledAfterPublish);
    assert_eq!(ticket.verdict(), None);
    assert_eq!(attempt.next_command(), None);
    ignored(&mut attempt, pub_ev(&id, PublishOutcome::Published));
    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Reconcile(_))
    ));
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn cancel_after_publish_result_or_during_sync_and_readback_never_reports_success() {
    let mut attempt = ready_publish("a");
    let id = attempt.attempt_id().clone();
    assert!(matches!(take(&mut attempt), CommitCommand::Publish { .. }));
    ok(&mut attempt, pub_ev(&id, PublishOutcome::Published));
    ok(&mut attempt, cancel_ev(&id));
    assert_eq!(
        ticket(&attempt).cause(),
        ReconcileCause::CancelledAfterPublish
    );
    assert_eq!(attempt.next_command(), None);

    let mut attempt = ready_publish("b");
    let id = attempt.attempt_id().clone();
    assert!(matches!(take(&mut attempt), CommitCommand::Publish { .. }));
    ok(&mut attempt, pub_ev(&id, PublishOutcome::Published));
    assert!(matches!(take(&mut attempt), CommitCommand::Sync));
    ok(&mut attempt, cancel_ev(&id));
    assert_eq!(
        ticket(&attempt).cause(),
        ReconcileCause::CancelledAfterPublish
    );
    assert_eq!(attempt.next_command(), None);
    ignored(&mut attempt, sync_ev(&id, SyncOutcome::Confirmed));

    let mut attempt = ready_publish("c");
    let id = attempt.attempt_id().clone();
    assert!(matches!(take(&mut attempt), CommitCommand::Publish { .. }));
    ok(&mut attempt, pub_ev(&id, PublishOutcome::Published));
    assert!(matches!(take(&mut attempt), CommitCommand::Sync));
    ok(&mut attempt, sync_ev(&id, SyncOutcome::Confirmed));
    assert!(matches!(take(&mut attempt), CommitCommand::ReadBack));
    ok(&mut attempt, cancel_ev(&id));
    assert_eq!(
        ticket(&attempt).cause(),
        ReconcileCause::CancelledAfterPublish
    );
    let late = rb_ev(&id, ReadBackOutcome::Observed(obs("cand-v1")));
    ignored(&mut attempt, late);
    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Reconcile(_))
    ));
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn cancel_after_sync_confirmed_before_readback_is_reconcile_only() {
    let mut attempt = ready_publish("ready-readback");
    let id = attempt.attempt_id().clone();
    assert!(matches!(take(&mut attempt), CommitCommand::Publish { .. }));
    ok(&mut attempt, pub_ev(&id, PublishOutcome::Published));
    assert!(matches!(take(&mut attempt), CommitCommand::Sync));
    ok(&mut attempt, sync_ev(&id, SyncOutcome::Confirmed));
    assert_eq!(attempt.outcome(), None);
    ok(&mut attempt, cancel_ev(&id));
    let ticket = ticket(&attempt);
    assert_eq!(ticket.cause(), ReconcileCause::CancelledAfterPublish);
    assert_eq!(ticket.verdict(), None);
    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Reconcile(_))
    ));
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn cancel_after_commit_is_a_late_event_and_keeps_committed() {
    let mut port = Port::existing();
    let mut attempt = CommitAttempt::begin(req("a", base(), None));
    drive(&mut attempt, &mut port);
    let id = attempt.attempt_id().clone();
    ignored(&mut attempt, cancel_ev(&id));
    committed(&attempt);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn wrong_ticket_events_cannot_touch_another_attempt() {
    let mut a = CommitAttempt::begin(req("attempt-a", base(), None));
    let mut b = CommitAttempt::begin(req("attempt-b", base(), None));
    let id_a = a.attempt_id().clone();
    let id_b = b.attempt_id().clone();
    assert!(matches!(take(&mut b), CommitCommand::Stage { .. }));
    wrong(&mut b, stage_ok(&id_a, "cand-v1"));
    assert_eq!(b.outcome(), None);
    assert_eq!(b.next_command(), None);
    wrong(&mut b, cancel_ev(&id_a));
    assert_eq!(b.outcome(), None);
    ok(&mut b, stage_ok(&id_b, "cand-v1"));
    assert!(matches!(take(&mut b), CommitCommand::Inspect));
    assert!(matches!(take(&mut a), CommitCommand::Stage { .. }));
}

#[test]
fn out_of_order_and_duplicate_events_are_ignored_without_second_publish() {
    let mut attempt = CommitAttempt::begin(req("a", base(), None));
    let id = attempt.attempt_id().clone();
    ignored(&mut attempt, pub_ev(&id, PublishOutcome::Published));
    assert!(matches!(take(&mut attempt), CommitCommand::Stage { .. }));
    assert_eq!(attempt.next_command(), None);
    ok(&mut attempt, stage_ok(&id, "cand-v1"));
    ignored(&mut attempt, stage_ok(&id, "cand-v1"));
    assert!(matches!(take(&mut attempt), CommitCommand::Inspect));
    assert_eq!(attempt.next_command(), None);
    ok(
        &mut attempt,
        inspect_ok(&id, obs("base-v1"), LeaseObservation::None),
    );
    assert!(matches!(take(&mut attempt), CommitCommand::Publish { .. }));
    assert_eq!(attempt.next_command(), None);
    ok(&mut attempt, pub_ev(&id, PublishOutcome::Published));
    ignored(&mut attempt, pub_ev(&id, PublishOutcome::Published));
    assert!(matches!(take(&mut attempt), CommitCommand::Sync));
    assert_eq!(attempt.next_command(), None);
    ok(&mut attempt, sync_ev(&id, SyncOutcome::Confirmed));
    ignored(&mut attempt, sync_ev(&id, SyncOutcome::Confirmed));
    assert!(matches!(take(&mut attempt), CommitCommand::ReadBack));
    let read = rb_ev(&id, ReadBackOutcome::Observed(obs("cand-v1")));
    ok(&mut attempt, read);
    committed(&attempt);
    let duplicate = rb_ev(&id, ReadBackOutcome::Observed(obs("cand-v1")));
    ignored(&mut attempt, duplicate);
    committed(&attempt);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn late_results_after_terminal_failure_cannot_change_outcome() {
    let mut port = Port::existing();
    port.stage = St::Fail(RefusalReason::CandidateRejected);
    let mut attempt = CommitAttempt::begin(req("a", base(), None));
    drive(&mut attempt, &mut port);
    let id = attempt.attempt_id().clone();
    np(&attempt, RefusalReason::CandidateRejected);
    ignored(&mut attempt, stage_ok(&id, "cand-v1"));
    np(&attempt, RefusalReason::CandidateRejected);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn staged_token_is_bound_to_its_attempt_on_publish_and_discard() {
    let mut attempt = ready_publish("publish-a");
    let id = attempt.attempt_id().clone();
    match take(&mut attempt) {
        CommitCommand::Publish { staged, .. } => assert_eq!(staged.attempt(), &id),
        other => panic!("expected publish, got {other:?}"),
    }

    let mut cancelled = staged("discard-b");
    let id = cancelled.attempt_id().clone();
    ok(&mut cancelled, cancel_ev(&id));
    match take(&mut cancelled) {
        CommitCommand::Discard { staged } => assert_eq!(staged.attempt(), &id),
        other => panic!("expected discard, got {other:?}"),
    }
}
