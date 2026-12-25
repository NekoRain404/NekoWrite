//! Pure NKO-106 commit-policy slice: ordering, refusal and reconciliation for
//! one guarded save attempt. No filesystem IO, clock, randomness or global
//! state lives here; the caller injects the attempt identity, baseline, lease
//! and candidate, and an injected [`CommitPort`] supplies every OS result.
//!
//! Ordering is the safety property: stage and validate a durable candidate,
//! re-read target and lease against the caller's baseline, publish atomically
//! behind a re-checked guard, sync per platform semantics, then read back.
//! Failures split at the publish boundary: before publish they are
//! `NotPublished`; an unknown publish, post-publish sync or read-back failure,
//! or cancellation after publish was issued is `Reconcile`, which reports no
//! success and permits only read-back reconciliation.
//!
//! This module is not wired into the desktop app yet and does not unlock real
//! saving or claim any platform durability guarantee by itself.

#![forbid(unsafe_code)]

mod commit;
#[cfg(test)]
mod commit_tests;
pub mod existing_file;
pub mod existing_file_replace;
pub mod fresh_root;
pub mod migration_marker;
pub mod paths;
#[cfg(test)]
mod reconcile_tests;
pub mod root_inventory;
pub mod root_probe;
pub mod save_history;
pub mod selected_file;
pub mod selected_file_read;
pub mod settings;
pub mod tex_project;
pub mod trash;

pub use commit::{CommitAttempt, CommitEvent, CommitEventKind, EventDisposition};

macro_rules! id_type {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $name(pub String);
    };
}
id_type!(
    AttemptId,
    "Unique caller-minted attempt identity; events are matched by it."
);
id_type!(
    LeaseId,
    "Caller-supplied lease identity claimed by this attempt."
);
id_type!(
    TargetIdentity,
    "Opaque live-target identity reported by the port."
);
id_type!(
    Fingerprint,
    "Opaque content fingerprint from the port; compared only."
);

/// Candidate bytes for one attempt, validated and persisted by the port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate(pub Vec<u8>);

/// What the caller proved about the live target before this attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Baseline {
    /// No target existed: publish must create without replacing anything.
    Absent,
    /// Target identity and content fingerprint, in that order.
    Existing(TargetIdentity, Fingerprint),
}

/// Live target identity and content fingerprint, in that order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TargetObservation {
    Absent,
    Present(TargetIdentity, Fingerprint),
}

/// Lease state observed by the port together with the target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaseObservation {
    None,
    Active(LeaseId),
    Expired(LeaseId),
}

/// Guard the port must re-check atomically before publishing. `Absent` means
/// create-only; `Existing` means guarded replace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishGuard {
    pub baseline: Baseline,
    pub lease: Option<LeaseId>,
}

/// Caller-injected inputs for one attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRequest {
    pub attempt: AttemptId,
    pub baseline: Baseline,
    pub lease: Option<LeaseId>,
    pub candidate: Candidate,
}

/// Opaque, policy-issued handle for a candidate the port reported as staged.
///
/// Only the policy creates it after a matching [`StageOutcome::Persisted`]
/// event for one [`AttemptId`] (the port reports only a fingerprint, so it
/// cannot fabricate the handle). It is bound to that attempt and moves by
/// value into publish or discard; it is neither cloneable nor constructible
/// outside this crate. Trust boundary: the port is the trusted OS adapter and
/// remains responsible for the exclusive temp and durable barrier; the handle
/// records only that the policy accepted a stage success for this attempt.
#[derive(Debug, PartialEq, Eq)]
pub struct Staged {
    attempt: AttemptId,
}

impl Staged {
    pub(crate) fn for_attempt(attempt: AttemptId) -> Self {
        Self { attempt }
    }

    /// Attempt this staged candidate belongs to; the port must reject use for
    /// any different attempt.
    pub fn attempt(&self) -> &AttemptId {
        &self.attempt
    }
}

/// Why an attempt is proven not to have published; never used for doubt after
/// a publish command was issued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalReason {
    CandidateRejected,
    PersistenceFailed,
    TargetUnreadable,
    TargetChanged,
    AlreadyExists,
    LeaseLost,
    UnsafeReplace,
    Cancelled,
}

/// Result of validating and durably staging the candidate. The policy creates
/// the opaque `Staged` handle after receiving `Persisted`; the port reports
/// only the verified fingerprint here.
#[derive(Debug, PartialEq, Eq)]
pub enum StageOutcome {
    Persisted(Fingerprint),
    Failed(RefusalReason),
}

/// Result of re-reading the target and lease before publish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InspectOutcome {
    Observed(TargetObservation, LeaseObservation),
    Failed,
}

/// Result of the guarded atomic publish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishOutcome {
    /// Candidate is atomically visible at the target.
    Published,
    /// Target unchanged and the staged temp was released.
    Refused(RefusalReason),
    /// Publish was issued and may or may not have taken effect.
    Unknown,
}

/// Result of the platform's post-publish sync/confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncOutcome {
    Confirmed,
    Failed,
}

/// Result of reading the live target back for verification or reconciliation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadBackOutcome {
    Observed(TargetObservation),
    Failed,
}

/// Platform file-adapter port required by the commit policy. The policy never
/// does IO or infers what an OS did; an adapter that cannot prove one of these
/// guarantees for its platform must refuse before touching the target.
///
/// Trust boundary: the port is a trusted storage adapter. These guarantees
/// describe what it must prove (and OS adapters must test later); the policy
/// enforces ordering, attempt tags, and that staged handles originate from its
/// own accepted stage results.
///
/// Guarantees:
/// - `stage`: exclusive temp owned by `attempt` (never existing, never another
///   attempt's temp), candidate written, verified, and flushed through the
///   platform durable barrier; `Persisted` returns the verified fingerprint;
///   `Failed` leaves the target unchanged with no usable staged candidate.
/// - `inspect`: target identity/content and authoritative lease state
///   (including expiry) from one read; `Failed` means unverifiable.
/// - `publish`: re-check the guard at the atomic publish point (baseline,
///   lease, and absence when the baseline is `Absent`) before atomically
///   publishing. An absent baseline must create without replacing anything;
///   replace is allowed only where atomic durable replacement with required
///   metadata is guaranteed, else `Refused(UnsafeReplace)` with no change.
///   `Refused` promises no change and release of only this attempt's staged
///   temp; `Published` promises visibility; `Unknown` means issued and maybe
///   applied, never a failure proof. `staged.attempt()` must equal `attempt`.
/// - `sync_after_publish`: platform sync; `Confirmed` only when durability and
///   visibility for that platform are established.
/// - `read_back`: read-only verification/reconciliation; never writes.
/// - `discard`: remove only this attempt's staged temp, never sweep others.
pub trait CommitPort {
    fn stage(&mut self, attempt: &AttemptId, candidate: &Candidate) -> StageOutcome;
    fn inspect(&mut self, attempt: &AttemptId) -> InspectOutcome;
    fn publish(
        &mut self,
        attempt: &AttemptId,
        staged: Staged,
        guard: &PublishGuard,
    ) -> PublishOutcome;
    fn sync_after_publish(&mut self, attempt: &AttemptId) -> SyncOutcome;
    fn read_back(&mut self, attempt: &AttemptId) -> ReadBackOutcome;
    fn discard(&mut self, attempt: &AttemptId, staged: Staged);
}

/// One action emitted at most once per phase; `Discard` only on a proven
/// pre-publish abort after staging.
#[derive(Debug, PartialEq, Eq)]
pub enum CommitCommand {
    Stage { candidate: Candidate },
    Inspect,
    Publish { staged: Staged, guard: PublishGuard },
    Sync,
    ReadBack,
    Discard { staged: Staged },
}

/// Why an attempt entered reconciliation-only state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReconcileCause {
    PublishUnknown,
    CancelledAfterPublish,
    SyncFailed,
    ReadBackFailed,
    ReadBackMismatch,
}

/// Terminal result of one attempt. Only `Committed` claims the save completed;
/// `Reconcile` is never a success and never a retry grant. Not cloneable: the
/// one authoritative reconciliation ticket stays owned by its attempt.
#[derive(Debug, PartialEq, Eq)]
pub enum CommitOutcome {
    /// Publish confirmed, post-publish sync confirmed, read-back matched.
    Committed(Fingerprint),
    /// Proven not published; retry only with a fresh attempt identity.
    NotPublished(RefusalReason),
    /// Publish issued but unproven: read-back reconciliation only.
    Reconcile(ReconcileTicket),
}

/// What a read-back shows: a content observation, never proof of durability
/// or of a successful commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReconcileVerdict {
    /// Target currently holds the candidate bytes; says nothing about
    /// durability or whether syncing completed.
    CandidatePresent,
    /// Target still matches the baseline identity and bytes (or is still absent).
    BaselinePresent,
    /// A third state, or baseline bytes under a different identity. When the
    /// candidate fingerprint equals the baseline fingerprint, a changed
    /// identity is also `Diverged`: it proves neither that the baseline stayed
    /// intact nor that this publish produced the bytes.
    Diverged,
    /// Same identity with candidate fingerprint equal to baseline fingerprint:
    /// read-back cannot distinguish baseline from candidate, so it must not be
    /// treated as a successful publish.
    Indeterminate,
}

/// Result of offering one read-back observation to a reconciliation ticket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReconcileStep {
    /// Wrong attempt, non-reconciling outcome, duplicate, or post-decision event.
    Ignored,
    /// Read-back failed; a read-only re-read may be attempted later.
    RetryRead,
    /// Ticket sealed with this verdict; later events are ignored.
    Decided(ReconcileVerdict),
}

/// Read-back-only ticket for an attempt whose publish was issued but unproven.
/// It is owned by its [`CommitAttempt`], reached read-only through
/// [`CommitAttempt::outcome`], and settled only through
/// [`CommitAttempt::observe_reconciliation`]. It exposes no publish or retry
/// operation and is not cloneable, so reconciliation can never overwrite,
/// republish, or split into contradictory copies. Only the first conclusive
/// observation decides the verdict; wrong-ticket, duplicate and post-decision
/// events are ignored.
#[derive(Debug, PartialEq, Eq)]
pub struct ReconcileTicket {
    attempt: AttemptId,
    baseline: Baseline,
    candidate: Fingerprint,
    cause: ReconcileCause,
    verdict: Option<ReconcileVerdict>,
}

impl ReconcileTicket {
    /// Attempt whose publish is unproven.
    pub fn attempt(&self) -> &AttemptId {
        &self.attempt
    }
    /// Baseline the uncertain attempt was compared against.
    pub fn baseline(&self) -> &Baseline {
        &self.baseline
    }
    /// Fingerprint of the candidate whose publish is unproven.
    pub fn candidate(&self) -> &Fingerprint {
        &self.candidate
    }
    /// Why reconciliation was required.
    pub fn cause(&self) -> ReconcileCause {
        self.cause
    }
    /// Sealed verdict, if a read-back has decided the ticket.
    pub fn verdict(&self) -> Option<ReconcileVerdict> {
        self.verdict
    }

    /// Offer a read-back observation tagged with `attempt`. A read failure is
    /// retryable and never seals the ticket; only the owning attempt calls this.
    pub(crate) fn observe(
        &mut self,
        attempt: &AttemptId,
        outcome: ReadBackOutcome,
    ) -> ReconcileStep {
        if attempt != &self.attempt || self.verdict.is_some() {
            return ReconcileStep::Ignored;
        }
        let ReadBackOutcome::Observed(target) = outcome else {
            return ReconcileStep::RetryRead;
        };
        let verdict = self.classify(&target);
        self.verdict = Some(verdict);
        ReconcileStep::Decided(verdict)
    }

    fn classify(&self, target: &TargetObservation) -> ReconcileVerdict {
        use Baseline::{Absent, Existing};
        use ReconcileVerdict::{BaselinePresent, CandidatePresent, Diverged, Indeterminate};
        use TargetObservation::{Absent as Gone, Present};
        match (&self.baseline, target) {
            (Absent, Gone) => BaselinePresent,
            (Absent, Present(_, seen)) => {
                if seen == &self.candidate {
                    CandidatePresent
                } else {
                    Diverged
                }
            }
            (Existing(..), Gone) => Diverged,
            (Existing(identity, base_fp), Present(seen_id, seen_fp)) => {
                if seen_fp == &self.candidate && seen_fp == base_fp {
                    if seen_id == identity {
                        Indeterminate
                    } else {
                        Diverged
                    }
                } else if seen_fp == &self.candidate {
                    CandidatePresent
                } else if seen_fp == base_fp && seen_id == identity {
                    BaselinePresent
                } else {
                    Diverged
                }
            }
        }
    }
}
