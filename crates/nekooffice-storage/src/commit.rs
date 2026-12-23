//! Commit attempt state machine and event filtering.
//!
//! The port contract and value types live in the crate root; this module owns
//! the typed phase machine: each command is emitted at most once per phase and
//! only matching, ordered, current-attempt events advance the attempt.

use crate::{
    AttemptId, Baseline, Candidate, CommitCommand, CommitOutcome, CommitRequest, Fingerprint,
    InspectOutcome, LeaseId, LeaseObservation, PublishGuard, PublishOutcome, ReadBackOutcome,
    ReconcileCause, ReconcileStep, ReconcileTicket, RefusalReason, StageOutcome, Staged,
    SyncOutcome, TargetObservation,
};

mod execution;

/// Port result or cancellation, tagged with the attempt that produced it.
#[derive(Debug, PartialEq, Eq)]
pub struct CommitEvent {
    pub attempt: AttemptId,
    pub kind: CommitEventKind,
}

/// Payload of a [`CommitEvent`].
#[derive(Debug, PartialEq, Eq)]
pub enum CommitEventKind {
    Stage(StageOutcome),
    Inspect(InspectOutcome),
    Publish(PublishOutcome),
    Sync(SyncOutcome),
    ReadBack(ReadBackOutcome),
    Cancel,
}

/// Whether an event changed the attempt state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventDisposition {
    Applied,
    IgnoredWrongAttempt,
    IgnoredUnexpected,
}

#[derive(Debug)]
enum Phase {
    ReadyToStage,
    Staging,
    CancellingStage,
    ReadyToInspect(Staged, Fingerprint),
    Inspecting(Staged, Fingerprint),
    ReadyToPublish(Staged, Fingerprint, PublishGuard),
    Publishing(Fingerprint),
    ReadyToSync(Fingerprint),
    Syncing(Fingerprint),
    ReadyToReadBack(Fingerprint),
    ReadingBack(Fingerprint),
    ReadyToDiscard(Staged, CommitOutcome),
}

/// Typed state machine for one commit attempt. Drive it by taking each
/// [`CommitCommand`], executing it on the port, and applying the tagged result
/// event; when `next_command` returns `None`, read [`outcome`](Self::outcome).
///
/// The outcome is read-only and not cloneable. A reconciliation ticket is
/// settled in place only through
/// [`observe_reconciliation`](Self::observe_reconciliation); there is no
/// mutable outcome accessor. External ports stay implementable and receive
/// attempt-bound opaque staged handles:
///
/// ```no_run
/// use nekooffice_storage::{
///     AttemptId, Candidate, CommitPort, Fingerprint, InspectOutcome, PublishGuard,
///     PublishOutcome, ReadBackOutcome, StageOutcome, Staged, SyncOutcome,
/// };
/// struct ExternalPort;
/// impl CommitPort for ExternalPort {
///     fn stage(&mut self, _: &AttemptId, _: &Candidate) -> StageOutcome {
///         StageOutcome::Persisted(Fingerprint("verified".into()))
///     }
///     fn inspect(&mut self, _: &AttemptId) -> InspectOutcome { InspectOutcome::Failed }
///     fn publish(&mut self, attempt: &AttemptId, staged: Staged, _: &PublishGuard)
///         -> PublishOutcome {
///         let _same_attempt = staged.attempt() == attempt;
///         PublishOutcome::Unknown
///     }
///     fn sync_after_publish(&mut self, _: &AttemptId) -> SyncOutcome { SyncOutcome::Failed }
///     fn read_back(&mut self, _: &AttemptId) -> ReadBackOutcome { ReadBackOutcome::Failed }
///     fn discard(&mut self, _: &AttemptId, _: Staged) {}
/// }
/// fn main() { let _port = ExternalPort; }
/// ```
///
/// Clone, fabrication and mutable-outcome access are compile errors:
///
/// ```compile_fail,E0277
/// fn needs_clone<T: Clone>() {}
/// fn main() { needs_clone::<nekooffice_storage::CommitOutcome>(); }
/// ```
///
/// ```compile_fail,E0277
/// fn needs_clone<T: Clone>() {}
/// fn main() { needs_clone::<nekooffice_storage::ReconcileTicket>(); }
/// ```
///
/// ```compile_fail,E0277
/// fn needs_clone<T: Clone>() {}
/// fn main() { needs_clone::<nekooffice_storage::Staged>(); }
/// ```
///
/// ```compile_fail,E0451
/// use nekooffice_storage::{AttemptId, Staged};
/// fn main() {
///     let _ = Staged { attempt: AttemptId("x".into()) };
/// }
/// ```
///
/// ```compile_fail,E0624
/// use nekooffice_storage::{AttemptId, Staged};
/// fn main() {
///     let _ = Staged::for_attempt(AttemptId("x".into()));
/// }
/// ```
///
/// ```compile_fail,E0599
/// fn mutate(attempt: &mut nekooffice_storage::CommitAttempt) {
///     let _ = attempt.outcome_mut();
/// }
/// fn main() {}
/// ```
///
/// ```compile_fail,E0599
/// fn take(attempt: nekooffice_storage::CommitAttempt) {
///     let _ = attempt.take_outcome();
/// }
/// fn main() {}
/// ```
///
/// ```compile_fail,E0624
/// fn settle(ticket: &mut nekooffice_storage::ReconcileTicket, id: &nekooffice_storage::AttemptId) {
///     let _ = ticket.observe(id, nekooffice_storage::ReadBackOutcome::Failed);
/// }
/// fn main() {}
/// ```
///
/// The one public reconciliation API settles the attempt-owned ticket:
///
/// ```no_run
/// use nekooffice_storage::{AttemptId, CommitAttempt, CommitOutcome, ReadBackOutcome};
/// fn settle(attempt: &mut CommitAttempt, id: &AttemptId) -> bool {
///     if matches!(attempt.outcome(), Some(CommitOutcome::Reconcile(_))) {
///         let _ = attempt.observe_reconciliation(id, ReadBackOutcome::Failed);
///         true
///     } else {
///         false
///     }
/// }
/// fn main() {}
/// ```
#[derive(Debug)]
pub struct CommitAttempt {
    attempt: AttemptId,
    baseline: Baseline,
    lease: Option<LeaseId>,
    candidate: Option<Candidate>,
    phase: Option<Phase>,
    outcome: Option<CommitOutcome>,
}

impl CommitAttempt {
    /// Start one attempt from caller-injected identity, baseline, lease and
    /// candidate. No IO happens until a command is taken and executed.
    pub fn begin(request: CommitRequest) -> Self {
        Self {
            attempt: request.attempt,
            baseline: request.baseline,
            lease: request.lease,
            candidate: Some(request.candidate),
            phase: Some(Phase::ReadyToStage),
            outcome: None,
        }
    }

    /// Identity used to tag every event for this attempt.
    pub fn attempt_id(&self) -> &AttemptId {
        &self.attempt
    }

    /// Terminal outcome, available after every command (including `Discard`)
    /// has been taken; `None` while the attempt is still in flight.
    pub fn outcome(&self) -> Option<&CommitOutcome> {
        self.outcome.as_ref()
    }

    /// Feed one read-back observation into the attempt's single owned
    /// reconciliation ticket. Returns `Ignored` for wrong attempt tags,
    /// non-reconciling outcomes, duplicates and sealed tickets; a read failure
    /// is retryable. This records content classification only and can never
    /// turn the outcome into a successful commit.
    pub fn observe_reconciliation(
        &mut self,
        attempt: &AttemptId,
        outcome: ReadBackOutcome,
    ) -> ReconcileStep {
        match self.outcome.as_mut() {
            Some(CommitOutcome::Reconcile(ticket)) => ticket.observe(attempt, outcome),
            _ => ReconcileStep::Ignored,
        }
    }

    /// Take the next action, at most once per phase; `None` while waiting for
    /// a result, between stages, or after termination.
    pub fn next_command(&mut self) -> Option<CommitCommand> {
        use Phase::*;
        let phase = self.phase.take()?;
        let (next, command) = match phase {
            ReadyToStage => match self.candidate.take() {
                Some(candidate) => (Staging, CommitCommand::Stage { candidate }),
                None => {
                    self.phase = Some(ReadyToStage);
                    return None;
                }
            },
            ReadyToInspect(staged, fp) => (Inspecting(staged, fp), CommitCommand::Inspect),
            ReadyToPublish(staged, fp, guard) => {
                (Publishing(fp), CommitCommand::Publish { staged, guard })
            }
            ReadyToSync(fp) => (Syncing(fp), CommitCommand::Sync),
            ReadyToReadBack(fp) => (ReadingBack(fp), CommitCommand::ReadBack),
            ReadyToDiscard(staged, outcome) => {
                self.outcome = Some(outcome);
                return Some(CommitCommand::Discard { staged });
            }
            other => {
                self.phase = Some(other);
                return None;
            }
        };
        self.phase = Some(next);
        Some(command)
    }

    /// Apply a tagged port result or cancellation. Wrong-ticket, duplicate,
    /// late and out-of-order events are ignored without changing the attempt.
    pub fn apply(&mut self, event: CommitEvent) -> EventDisposition {
        use crate::CommitEventKind::{Cancel, Inspect, Publish, ReadBack, Stage, Sync};
        use crate::CommitOutcome::{Committed, NotPublished};
        use Phase::*;
        let CommitEvent { attempt, kind } = event;
        if attempt != self.attempt {
            return EventDisposition::IgnoredWrongAttempt;
        }
        let Some(phase) = self.phase.take() else {
            return EventDisposition::IgnoredUnexpected;
        };
        match (phase, kind) {
            (Staging, Stage(StageOutcome::Persisted(fp))) => {
                let staged = Staged::for_attempt(self.attempt.clone());
                self.phase = Some(ReadyToInspect(staged, fp));
            }
            (Staging, Stage(StageOutcome::Failed(reason))) => self.finish(NotPublished(reason)),
            (CancellingStage, Stage(StageOutcome::Persisted(_))) => {
                let staged = Staged::for_attempt(self.attempt.clone());
                let cancelled = NotPublished(RefusalReason::Cancelled);
                self.phase = Some(ReadyToDiscard(staged, cancelled));
            }
            (CancellingStage, Stage(StageOutcome::Failed(_))) => {
                self.finish(NotPublished(RefusalReason::Cancelled));
            }
            (Inspecting(staged, fp), Inspect(InspectOutcome::Observed(target, lease))) => {
                match self.verify_observation(&target, &lease) {
                    Ok(guard) => self.phase = Some(ReadyToPublish(staged, fp, guard)),
                    Err(reason) => {
                        self.phase = Some(ReadyToDiscard(staged, NotPublished(reason)));
                    }
                }
            }
            (Inspecting(staged, _), Inspect(InspectOutcome::Failed)) => {
                let reason = RefusalReason::TargetUnreadable;
                self.phase = Some(ReadyToDiscard(staged, NotPublished(reason)));
            }
            (Publishing(fp), Publish(PublishOutcome::Published)) => {
                self.phase = Some(ReadyToSync(fp));
            }
            (Publishing(_), Publish(PublishOutcome::Refused(reason))) => {
                self.finish(NotPublished(reason));
            }
            (Publishing(fp), Publish(PublishOutcome::Unknown)) => {
                self.reconcile(fp, ReconcileCause::PublishUnknown);
            }
            (Syncing(fp), Sync(SyncOutcome::Confirmed)) => {
                self.phase = Some(ReadyToReadBack(fp));
            }
            (Syncing(fp), Sync(SyncOutcome::Failed)) => {
                self.reconcile(fp, ReconcileCause::SyncFailed);
            }
            (ReadingBack(fp), ReadBack(outcome)) => {
                let matched = matches!(
                    &outcome,
                    ReadBackOutcome::Observed(TargetObservation::Present(_, seen)) if seen == &fp
                );
                if matched {
                    self.finish(Committed(fp));
                } else {
                    let cause = match outcome {
                        ReadBackOutcome::Failed => ReconcileCause::ReadBackFailed,
                        ReadBackOutcome::Observed(_) => ReconcileCause::ReadBackMismatch,
                    };
                    self.reconcile(fp, cause);
                }
            }
            (ReadyToStage, Cancel) => self.finish(NotPublished(RefusalReason::Cancelled)),
            (Staging, Cancel) => self.phase = Some(CancellingStage),
            (ReadyToInspect(staged, _), Cancel)
            | (Inspecting(staged, _), Cancel)
            | (ReadyToPublish(staged, _, _), Cancel) => {
                let cancelled = NotPublished(RefusalReason::Cancelled);
                self.phase = Some(ReadyToDiscard(staged, cancelled));
            }
            (Publishing(fp), Cancel)
            | (ReadyToSync(fp), Cancel)
            | (Syncing(fp), Cancel)
            | (ReadyToReadBack(fp), Cancel)
            | (ReadingBack(fp), Cancel) => {
                self.reconcile(fp, ReconcileCause::CancelledAfterPublish);
            }
            (other, _) => {
                self.phase = Some(other);
                return EventDisposition::IgnoredUnexpected;
            }
        }
        EventDisposition::Applied
    }

    fn finish(&mut self, outcome: CommitOutcome) {
        self.phase = None;
        self.outcome = Some(outcome);
    }

    fn reconcile(&mut self, candidate: Fingerprint, cause: ReconcileCause) {
        let ticket = ReconcileTicket {
            attempt: self.attempt.clone(),
            baseline: self.baseline.clone(),
            candidate,
            cause,
            verdict: None,
        };
        self.finish(CommitOutcome::Reconcile(ticket));
    }

    fn verify_observation(
        &self,
        target: &TargetObservation,
        lease: &LeaseObservation,
    ) -> Result<PublishGuard, RefusalReason> {
        use crate::Baseline::{Absent, Existing};
        use crate::LeaseObservation::{Active, None as NoLease};
        use crate::TargetObservation::{Absent as Gone, Present};
        match (&self.baseline, target) {
            (Absent, Gone) => {}
            (Absent, Present(..)) => return Err(RefusalReason::AlreadyExists),
            (Existing(id, fp), Present(seen_id, seen_fp)) if seen_id == id && seen_fp == fp => {}
            _ => return Err(RefusalReason::TargetChanged),
        }
        match (&self.lease, lease) {
            (None, NoLease) => {}
            (Some(expected), Active(actual)) if expected == actual => {}
            _ => return Err(RefusalReason::LeaseLost),
        }
        Ok(PublishGuard {
            baseline: self.baseline.clone(),
            lease: self.lease.clone(),
        })
    }
}
