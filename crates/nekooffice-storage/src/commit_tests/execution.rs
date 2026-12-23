use super::{Ins, Port, Pub, Rb, St, Sy, aid, base, fp, obs, req};
use crate::{
    Baseline, CommitAttempt, CommitOutcome, LeaseObservation, ReadBackOutcome, ReconcileCause,
    ReconcileStep, ReconcileVerdict, RefusalReason, TargetObservation,
};

fn run(port: &mut Port, id: &str, cancel_at: u32) -> (CommitAttempt, u32) {
    let mut polls = 0u32;
    let attempt = CommitAttempt::execute(req(id, base(), None), port, || {
        polls += 1;
        polls >= cancel_at
    });
    (attempt, polls)
}

fn reconcile_ticket(attempt: &CommitAttempt) -> &crate::ReconcileTicket {
    match attempt.outcome() {
        Some(CommitOutcome::Reconcile(ticket)) => ticket,
        other => panic!("expected reconcile outcome, got {other:?}"),
    }
}

#[test]
fn execute_commits_success_in_port_order_and_polls_each_phase_once() {
    let mut port = Port::existing();
    let (mut attempt, polls) = run(&mut port, "exec-ok", u32::MAX);

    assert_eq!(
        port.kinds(),
        ["stage", "inspect", "publish", "sync", "read_back"]
    );
    assert_eq!(port.publishes(), 1);
    assert!(port.calls.iter().all(|call| call.attempt == "exec-ok"));
    assert_eq!(polls, 5);
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::Committed(fp("cand-v1")))
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_and_reconcile_once_accept_unsized_commit_port() {
    let mut port = Port::existing();
    port.publish = Pub::Unknown;
    let mut attempt = CommitAttempt::execute(
        req("exec-dyn", base(), None),
        &mut port as &mut dyn crate::CommitPort,
        || false,
    );
    assert_eq!(
        attempt.reconcile_once(&mut port as &mut dyn crate::CommitPort),
        ReconcileStep::Decided(ReconcileVerdict::CandidatePresent)
    );
    assert_eq!(port.kinds(), ["stage", "inspect", "publish", "read_back"]);
}

#[test]
fn execute_stage_refusal_stops_without_polling_after_terminal() {
    let mut port = Port::existing();
    port.stage = St::Fail(RefusalReason::PersistenceFailed);
    let (mut attempt, polls) = run(&mut port, "exec-stage-refuse", 2);

    assert_eq!(port.kinds(), ["stage"]);
    assert_eq!(port.publishes(), 0);
    assert_eq!(polls, 1);
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::NotPublished(
            RefusalReason::PersistenceFailed
        ))
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_inspect_refusal_discards_without_polling_pending_discard() {
    let mut port = Port::existing();
    port.inspect = Ins::Seen(obs("other"), LeaseObservation::None);
    let (mut attempt, polls) = run(&mut port, "exec-inspect-refuse", 3);

    assert_eq!(port.kinds(), ["stage", "inspect", "discard"]);
    assert_eq!(port.publishes(), 0);
    assert_eq!(polls, 2);
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::NotPublished(RefusalReason::TargetChanged))
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_publish_refusal_does_not_retry_or_poll_after_terminal() {
    let mut port = Port::existing();
    port.publish = Pub::Refused(RefusalReason::UnsafeReplace);
    let (mut attempt, polls) = run(&mut port, "exec-publish-refuse", 4);

    assert_eq!(port.kinds(), ["stage", "inspect", "publish"]);
    assert_eq!(port.publishes(), 1);
    assert_eq!(polls, 3);
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::NotPublished(RefusalReason::UnsafeReplace))
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_cancel_before_stage_does_no_io() {
    let mut port = Port::existing();
    let (mut attempt, polls) = run(&mut port, "exec-cancel-before-stage", 1);

    assert!(port.kinds().is_empty());
    assert_eq!(polls, 1);
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::NotPublished(RefusalReason::Cancelled))
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_cancel_after_stage_discards_only_this_attempt() {
    let mut port = Port::existing();
    let (mut attempt, polls) = run(&mut port, "exec-cancel-stage", 2);

    assert_eq!(port.kinds(), ["stage", "discard"]);
    assert_eq!(port.publishes(), 0);
    assert_eq!(polls, 2);
    assert!(
        port.calls
            .iter()
            .all(|call| call.attempt == "exec-cancel-stage")
    );
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::NotPublished(RefusalReason::Cancelled))
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_cancel_before_publish_discards_without_publishing() {
    let mut port = Port::existing();
    let (mut attempt, polls) = run(&mut port, "exec-cancel-publish", 3);

    assert_eq!(port.kinds(), ["stage", "inspect", "discard"]);
    assert_eq!(port.publishes(), 0);
    assert_eq!(polls, 3);
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::NotPublished(RefusalReason::Cancelled))
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_cancel_after_publish_result_reconciles_without_sync_or_retry() {
    let mut port = Port::existing();
    let (mut attempt, polls) = run(&mut port, "exec-cancel-after-publish", 4);

    assert_eq!(port.kinds(), ["stage", "inspect", "publish"]);
    assert_eq!(port.publishes(), 1);
    assert_eq!(polls, 4);
    let ticket = reconcile_ticket(&attempt);
    assert_eq!(ticket.attempt(), &aid("exec-cancel-after-publish"));
    assert_eq!(ticket.cause(), ReconcileCause::CancelledAfterPublish);
    assert_eq!(ticket.verdict(), None);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_cancel_after_sync_confirmed_reconciles_before_readback() {
    let mut port = Port::existing();
    let (mut attempt, polls) = run(&mut port, "exec-cancel-after-sync", 5);

    assert_eq!(port.kinds(), ["stage", "inspect", "publish", "sync"]);
    assert_eq!(port.publishes(), 1);
    assert_eq!(polls, 5);
    assert_eq!(
        reconcile_ticket(&attempt).cause(),
        ReconcileCause::CancelledAfterPublish
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_late_cancel_after_readback_settles_is_never_polled() {
    let mut port = Port::existing();
    let mut polls = 0u32;
    let mut attempt =
        CommitAttempt::execute(req("exec-late-cancel", base(), None), &mut port, || {
            polls += 1;
            assert!(
                polls <= 5,
                "cancellation must not be polled after read-back settles"
            );
            false
        });

    assert_eq!(polls, 5);
    assert_eq!(
        attempt.outcome(),
        Some(&CommitOutcome::Committed(fp("cand-v1")))
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_unknown_publish_enters_reconcile_without_more_io() {
    let mut port = Port::existing();
    port.publish = Pub::Unknown;
    let (mut attempt, polls) = run(&mut port, "exec-unknown", 4);

    assert_eq!(port.kinds(), ["stage", "inspect", "publish"]);
    assert_eq!(port.publishes(), 1);
    assert_eq!(polls, 3);
    let ticket = reconcile_ticket(&attempt);
    assert_eq!(ticket.attempt(), &aid("exec-unknown"));
    assert_eq!(ticket.baseline(), &base());
    assert_eq!(ticket.candidate(), &fp("cand-v1"));
    assert_eq!(ticket.cause(), ReconcileCause::PublishUnknown);
    assert_eq!(ticket.verdict(), None);
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_sync_failure_reconciles_without_readback_success_or_retry() {
    let mut port = Port::existing();
    port.sync = Sy::Fail;
    let (mut attempt, polls) = run(&mut port, "exec-sync-fail", 5);

    assert_eq!(port.kinds(), ["stage", "inspect", "publish", "sync"]);
    assert_eq!(port.publishes(), 1);
    assert_eq!(polls, 4);
    assert_eq!(
        reconcile_ticket(&attempt).cause(),
        ReconcileCause::SyncFailed
    );
    assert_eq!(attempt.next_command(), None);
}

#[test]
fn execute_readback_failure_or_mismatch_reconciles_and_never_reports_success() {
    let cases = [
        (Rb::Fail, ReconcileCause::ReadBackFailed),
        (Rb::Seen(obs("other")), ReconcileCause::ReadBackMismatch),
        (
            Rb::Seen(TargetObservation::Absent),
            ReconcileCause::ReadBackMismatch,
        ),
    ];
    for (spec, cause) in cases {
        let mut port = Port::existing();
        port.read_back = spec;
        let (mut attempt, polls) = run(&mut port, "exec-readback", 6);

        assert_eq!(
            port.kinds(),
            ["stage", "inspect", "publish", "sync", "read_back"]
        );
        assert_eq!(port.publishes(), 1);
        assert_eq!(polls, 5);
        let ticket = reconcile_ticket(&attempt);
        assert_eq!(ticket.cause(), cause);
        assert_eq!(ticket.verdict(), None);
        assert_eq!(attempt.next_command(), None);
    }
}

#[test]
fn execute_create_baseline_reconcile_once_decides_candidate_present() {
    let mut port = Port::create();
    port.publish = Pub::Unknown;
    let mut attempt = CommitAttempt::execute(
        req("exec-create-reconcile", Baseline::Absent, None),
        &mut port,
        || false,
    );

    assert_eq!(
        attempt.reconcile_once(&mut port),
        ReconcileStep::Decided(ReconcileVerdict::CandidatePresent)
    );
    assert_eq!(port.kinds(), ["stage", "inspect", "publish", "read_back"]);
    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Reconcile(_))
    ));
}

#[test]
fn reconcile_once_reads_once_then_ignores_decided_without_io() {
    let mut port = Port::existing();
    port.publish = Pub::Unknown;
    let mut attempt = CommitAttempt::execute(req("exec-once", base(), None), &mut port, || false);

    assert_eq!(
        attempt.observe_reconciliation(&aid("exec-old"), ReadBackOutcome::Observed(obs("cand-v1"))),
        ReconcileStep::Ignored
    );
    let before = port.calls.len();
    assert_eq!(
        attempt.reconcile_once(&mut port),
        ReconcileStep::Decided(ReconcileVerdict::CandidatePresent)
    );
    assert_eq!(port.calls.len(), before + 1);
    assert_eq!(port.calls.last().map(|call| call.kind), Some("read_back"));
    assert_eq!(
        port.calls.last().map(|call| call.attempt.as_str()),
        Some("exec-once")
    );
    assert_eq!(
        reconcile_ticket(&attempt).verdict(),
        Some(ReconcileVerdict::CandidatePresent)
    );

    let sealed = port.calls.len();
    port.read_back = Rb::Seen(obs("base-v1"));
    assert_eq!(attempt.reconcile_once(&mut port), ReconcileStep::Ignored);
    assert_eq!(port.calls.len(), sealed);
    assert_eq!(
        attempt
            .observe_reconciliation(&aid("exec-once"), ReadBackOutcome::Observed(obs("base-v1"))),
        ReconcileStep::Ignored
    );
    assert_eq!(
        reconcile_ticket(&attempt).verdict(),
        Some(ReconcileVerdict::CandidatePresent)
    );
}

#[test]
fn reconcile_once_retries_only_failed_read_then_seals() {
    let mut port = Port::existing();
    port.publish = Pub::Unknown;
    port.read_back = Rb::Fail;
    let mut attempt = CommitAttempt::execute(req("exec-retry", base(), None), &mut port, || false);

    assert_eq!(attempt.reconcile_once(&mut port), ReconcileStep::RetryRead);
    assert_eq!(reconcile_ticket(&attempt).verdict(), None);
    assert_eq!(port.kinds(), ["stage", "inspect", "publish", "read_back"]);

    port.read_back = Rb::Seen(obs("third"));
    assert_eq!(
        attempt.reconcile_once(&mut port),
        ReconcileStep::Decided(ReconcileVerdict::Diverged)
    );
    assert_eq!(
        port.kinds(),
        ["stage", "inspect", "publish", "read_back", "read_back"]
    );
    assert_eq!(attempt.reconcile_once(&mut port), ReconcileStep::Ignored);
    assert_eq!(port.kinds().len(), 5);
    assert_eq!(port.publishes(), 1);
}

#[test]
fn reconcile_once_is_ignored_with_zero_io_for_non_reconcile_and_in_flight() {
    let mut port = Port::existing();
    let mut fresh = CommitAttempt::begin(req("exec-fresh", base(), None));
    assert_eq!(fresh.reconcile_once(&mut port), ReconcileStep::Ignored);
    assert!(port.kinds().is_empty());

    let mut port = Port::existing();
    let mut committed =
        CommitAttempt::execute(req("exec-committed", base(), None), &mut port, || false);
    let calls = port.calls.len();
    assert_eq!(committed.reconcile_once(&mut port), ReconcileStep::Ignored);
    assert_eq!(port.calls.len(), calls);

    let mut port = Port::existing();
    port.stage = St::Fail(RefusalReason::CandidateRejected);
    let mut refused =
        CommitAttempt::execute(req("exec-refused", base(), None), &mut port, || false);
    let calls = port.calls.len();
    assert_eq!(refused.reconcile_once(&mut port), ReconcileStep::Ignored);
    assert_eq!(port.calls.len(), calls);
}

#[test]
fn reconcile_once_uses_own_attempt_id_with_shared_port_and_competition() {
    let mut port = Port::existing();
    port.publish = Pub::Unknown;
    let mut first = CommitAttempt::execute(req("exec-a", base(), None), &mut port, || false);
    let mut second = CommitAttempt::execute(req("exec-b", base(), None), &mut port, || false);

    let before = port.calls.len();
    assert_eq!(
        first.reconcile_once(&mut port),
        ReconcileStep::Decided(ReconcileVerdict::CandidatePresent)
    );
    assert_eq!(
        second.reconcile_once(&mut port),
        ReconcileStep::Decided(ReconcileVerdict::CandidatePresent)
    );
    let reads = &port.calls[before..];
    assert_eq!(reads.len(), 2);
    assert_eq!(reads[0].kind, "read_back");
    assert_eq!(reads[0].attempt, "exec-a");
    assert_eq!(reads[1].kind, "read_back");
    assert_eq!(reads[1].attempt, "exec-b");
    assert_eq!(port.publishes(), 2);

    let sealed = port.calls.len();
    port.read_back = Rb::Seen(obs("base-v1"));
    assert_eq!(first.reconcile_once(&mut port), ReconcileStep::Ignored);
    assert_eq!(second.reconcile_once(&mut port), ReconcileStep::Ignored);
    assert_eq!(port.calls.len(), sealed);
    assert_eq!(
        reconcile_ticket(&first).verdict(),
        Some(ReconcileVerdict::CandidatePresent)
    );
    assert_eq!(
        reconcile_ticket(&second).verdict(),
        Some(ReconcileVerdict::CandidatePresent)
    );
}
