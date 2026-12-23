//! Synchronous execution and read-only reconciliation entry points for one
//! commit attempt. Both reuse the phase machine in `commit.rs`; they add no
//! states, outcomes, or IO of their own.

use super::{CommitAttempt, Phase};
use crate::{
    CommitCommand, CommitEvent, CommitEventKind, CommitOutcome, CommitPort, CommitRequest,
    ReconcileStep,
};

impl CommitAttempt {
    /// Create a fresh attempt and drive it to a terminal outcome on the
    /// exclusively borrowed injected port.
    ///
    /// The caller must mint a unique [`AttemptId`](crate::AttemptId) per
    /// attempt; every event is tagged and filtered by this attempt's own id,
    /// so, like the port contract, the driver cannot distinguish a second live
    /// attempt that reuses the same id. All OS effects go through the same
    /// trusted-port boundary described on [`CommitPort`]; this driver performs
    /// no IO, fabricates no result and never reinterprets an outcome (unknown
    /// publish, sync failure and read-back mismatch still reconcile).
    ///
    /// This is synchronous blocking work and must run on a worker thread, not
    /// the UI thread; UI code only consumes the returned outcome. `cancelled`
    /// is polled only at command boundaries before the next command is taken,
    /// so an in-flight port call is never preempted. Before publish,
    /// cancellation only clears this attempt's staged temp (if any) without
    /// touching the target; once publish was issued it follows the existing
    /// reconciliation policy. Polling stops at a terminal outcome or pending
    /// discard, including after the final read-back settles.
    pub fn execute<P: CommitPort + ?Sized>(
        request: CommitRequest,
        port: &mut P,
        mut cancelled: impl FnMut() -> bool,
    ) -> Self {
        let mut attempt = Self::begin(request);
        while attempt.phase.is_some() {
            let pending_discard = matches!(attempt.phase.as_ref(), Some(Phase::ReadyToDiscard(..)));
            if !pending_discard && attempt.outcome.is_none() && cancelled() {
                let id = attempt.attempt.clone();
                let _ = attempt.apply(CommitEvent {
                    attempt: id,
                    kind: CommitEventKind::Cancel,
                });
            }
            let Some(command) = attempt.next_command() else {
                break;
            };
            let id = attempt.attempt.clone();
            match command {
                CommitCommand::Stage { candidate } => {
                    let outcome = port.stage(&id, &candidate);
                    let _ = attempt.apply(CommitEvent {
                        attempt: id,
                        kind: CommitEventKind::Stage(outcome),
                    });
                }
                CommitCommand::Inspect => {
                    let outcome = port.inspect(&id);
                    let _ = attempt.apply(CommitEvent {
                        attempt: id,
                        kind: CommitEventKind::Inspect(outcome),
                    });
                }
                CommitCommand::Publish { staged, guard } => {
                    let outcome = port.publish(&id, staged, &guard);
                    let _ = attempt.apply(CommitEvent {
                        attempt: id,
                        kind: CommitEventKind::Publish(outcome),
                    });
                }
                CommitCommand::Sync => {
                    let outcome = port.sync_after_publish(&id);
                    let _ = attempt.apply(CommitEvent {
                        attempt: id,
                        kind: CommitEventKind::Sync(outcome),
                    });
                }
                CommitCommand::ReadBack => {
                    let outcome = port.read_back(&id);
                    let _ = attempt.apply(CommitEvent {
                        attempt: id,
                        kind: CommitEventKind::ReadBack(outcome),
                    });
                }
                CommitCommand::Discard { staged } => port.discard(&id, staged),
            }
        }
        attempt
    }

    /// Perform at most one read-only reconciliation read for this attempt.
    ///
    /// Only an undecided [`CommitOutcome::Reconcile`] ticket performs IO: it
    /// calls [`CommitPort::read_back`] once with this attempt's own id (never
    /// a caller-supplied id) through the same trusted-port boundary, then
    /// offers the observation to the existing ticket. A read failure returns
    /// [`ReconcileStep::RetryRead`] and leaves the ticket open for retry; a
    /// conclusive observation seals it. Non-reconciling outcomes, in-flight
    /// attempts and already-decided tickets return [`ReconcileStep::Ignored`]
    /// without any port call. Publish, retry, sync and discard are never
    /// reachable here. Blocking IO: call from a worker thread, not the UI
    /// thread.
    pub fn reconcile_once<P: CommitPort + ?Sized>(&mut self, port: &mut P) -> ReconcileStep {
        let undecided = matches!(
            &self.outcome,
            Some(CommitOutcome::Reconcile(ticket)) if ticket.verdict().is_none()
        );
        if !undecided {
            return ReconcileStep::Ignored;
        }
        let id = self.attempt.clone();
        let outcome = port.read_back(&id);
        self.observe_reconciliation(&id, outcome)
    }
}
