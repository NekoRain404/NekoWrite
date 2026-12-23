//! Create-only persistence of one caller-confirmed intent, not a migration
//! journal, root validation or authority to copy or switch data.

use std::fmt;

pub use nekooffice_storage::{
    AttemptId, CommitPort, Fingerprint, ReconcileCause, ReconcileStep, ReconcileTicket,
    ReconcileVerdict, RefusalReason,
};
use nekooffice_storage::{Baseline, Candidate, CommitAttempt, CommitOutcome, CommitRequest};

mod codec;

pub use codec::{IntentCodecError, IntentField, MAX_BINDING_FIELD_BYTES, MAX_ENCODED_INTENT_BYTES};

/// Opaque confirmation binding. Fields are compared byte-for-byte, not parsed
/// as paths or versions. Debug output includes lengths, never the raw fields.
#[derive(Clone, PartialEq, Eq)]
pub struct IntentBinding {
    source: Vec<u8>,
    target: Vec<u8>,
    version: Vec<u8>,
    confirmation: Vec<u8>,
}

impl fmt::Debug for IntentBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IntentBinding")
            .field("source_len", &self.source.len())
            .field("target_len", &self.target.len())
            .field("version_len", &self.version.len())
            .field("confirmation_len", &self.confirmation.len())
            .finish()
    }
}

impl IntentBinding {
    pub fn new(
        source: impl AsRef<[u8]>,
        target: impl AsRef<[u8]>,
        version: impl AsRef<[u8]>,
        confirmation: impl AsRef<[u8]>,
    ) -> Result<Self, IntentCodecError> {
        let fields = [
            source.as_ref(),
            target.as_ref(),
            version.as_ref(),
            confirmation.as_ref(),
        ];
        for (field, bytes) in IntentField::ALL.into_iter().zip(fields) {
            codec::validate_field(field, bytes)?;
        }
        Ok(Self {
            source: fields[0].to_vec(),
            target: fields[1].to_vec(),
            version: fields[2].to_vec(),
            confirmation: fields[3].to_vec(),
        })
    }

    pub fn source(&self) -> &[u8] {
        &self.source
    }
    pub fn target(&self) -> &[u8] {
        &self.target
    }
    pub fn version(&self) -> &[u8] {
        &self.version
    }
    pub fn confirmation(&self) -> &[u8] {
        &self.confirmation
    }

    /// Private fixture encoding, not the existing migration marker protocol.
    pub fn encode(&self) -> Vec<u8> {
        codec::encode(self)
    }

    pub fn decode(record: &[u8]) -> Result<Self, IntentCodecError> {
        codec::decode(record)
    }
}

/// Receipt for the current injected port's slot only. It proves confirmed
/// create, sync and read-back; it grants no copy, switch or global ownership.
///
/// Receipts cannot be constructed or cloned by callers:
///
/// ```compile_fail,E0451
/// use nekooffice_migration::persisted_intent::PersistedIntent;
/// let receipt = PersistedIntent { binding: todo!(), attempt_id: todo!(), fingerprint: todo!() };
/// ```
///
/// ```compile_fail,E0277
/// fn requires_clone<T: Clone>() {}
/// requires_clone::<nekooffice_migration::persisted_intent::PersistedIntent>();
/// ```
#[derive(Debug)]
pub struct PersistedIntent {
    binding: IntentBinding,
    attempt_id: AttemptId,
    fingerprint: Fingerprint,
}

impl PersistedIntent {
    pub fn binding(&self) -> &IntentBinding {
        &self.binding
    }
    pub fn attempt_id(&self) -> &AttemptId {
        &self.attempt_id
    }
    pub fn fingerprint(&self) -> &Fingerprint {
        &self.fingerprint
    }
}

/// An uncertain attempt retains only its original read-only reconciliation
/// path. Matching bytes cannot establish the missing durability guarantee.
/// The owned attempt is not exposed for event injection or another execution:
///
/// ```compile_fail,E0616
/// use nekooffice_migration::persisted_intent::IntentReconciliation;
/// fn bypass(value: &mut IntentReconciliation) { value.attempt.next_command(); }
/// ```
///
/// ```compile_fail,E0277
/// fn requires_clone<T: Clone>() {}
/// requires_clone::<nekooffice_migration::persisted_intent::IntentReconciliation>();
/// ```
#[derive(Debug)]
pub struct IntentReconciliation {
    binding: IntentBinding,
    attempt: Box<CommitAttempt>,
}

impl IntentReconciliation {
    pub fn binding(&self) -> &IntentBinding {
        &self.binding
    }

    pub fn ticket(&self) -> &ReconcileTicket {
        match self.attempt.outcome() {
            Some(nekooffice_storage::CommitOutcome::Reconcile(ticket)) => ticket,
            _ => unreachable!("only reconciling attempts enter IntentReconciliation"),
        }
    }

    /// Read back once through the original authorized port and slot.
    ///
    /// Callers must supply the original authorized port bound to the same slot
    /// used by `persist_intent`. As at the `CommitPort` trust boundary, port
    /// identity is not bound or checked here: matching bytes from another slot
    /// describe only that supplied slot, not this intent's original publication.
    /// A reconciliation verdict never upgrades into a `PersistedIntent` receipt.
    pub fn reconcile_once<P: CommitPort + ?Sized>(&mut self, port: &mut P) -> ReconcileStep {
        self.attempt.reconcile_once(port)
    }
}

#[derive(Debug)]
pub enum IntentPersistenceResult {
    Persisted(PersistedIntent),
    NotPublished(RefusalReason),
    /// Existing records need an external read-only protocol. This result owns
    /// no fabricated reconciliation ticket and never permits automatic retry.
    ExternalReconciliationRequired {
        attempt_id: AttemptId,
    },
    ReconciliationRequired(IntentReconciliation),
}

/// Drive one create-only commit attempt against the injected port and return
/// the owned attempt so callers can map its terminal classification. Shared
/// with the migration intent marker service; the state machine, ordering and
/// refusal policy are the storage commit attempt's, never a second policy.
pub(crate) fn execute_create_only_attempt<P: CommitPort + ?Sized>(
    attempt_id: AttemptId,
    candidate_bytes: Vec<u8>,
    port: &mut P,
    cancelled: impl FnMut() -> bool,
) -> CommitAttempt {
    let request = CommitRequest {
        attempt: attempt_id,
        baseline: Baseline::Absent,
        lease: None,
        candidate: Candidate(candidate_bytes),
    };
    CommitAttempt::execute(request, port, cancelled)
}

/// Persist one intent through the existing trusted port. The caller supplies
/// a unique attempt ID and cancellation; run blocking ports off the UI thread.
///
/// The adapter, not this receipt, establishes the slot's authorization and
/// durable barriers. No canonical slot or global migration owner is selected
/// here. Cancellation follows commit command boundaries: a running port call
/// is not preempted, and cancellation after publish remains reconciliation-only.
pub fn persist_intent<P: CommitPort + ?Sized>(
    binding: IntentBinding,
    attempt_id: AttemptId,
    port: &mut P,
    cancelled: impl FnMut() -> bool,
) -> IntentPersistenceResult {
    let attempt =
        execute_create_only_attempt(attempt_id.clone(), binding.encode(), port, cancelled);
    // The synchronous driver completes every emitted command before returning.
    // Keep its terminal classification: content reconciliation cannot establish
    // a missing publish/sync barrier and must never manufacture a receipt.
    match attempt
        .outcome()
        .expect("synchronous commit execution always returns a terminal outcome")
    {
        CommitOutcome::Committed(fingerprint) => {
            IntentPersistenceResult::Persisted(PersistedIntent {
                binding,
                attempt_id,
                fingerprint: fingerprint.clone(),
            })
        }
        CommitOutcome::NotPublished(RefusalReason::AlreadyExists) => {
            IntentPersistenceResult::ExternalReconciliationRequired { attempt_id }
        }
        CommitOutcome::NotPublished(reason) => IntentPersistenceResult::NotPublished(*reason),
        CommitOutcome::Reconcile(_) => {
            IntentPersistenceResult::ReconciliationRequired(IntentReconciliation {
                binding,
                attempt: Box::new(attempt),
            })
        }
    }
}
