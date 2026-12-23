use std::collections::VecDeque;
use std::sync::{Arc, Barrier, Mutex};

use nekooffice_migration::persisted_intent::{AttemptId, IntentBinding};
use nekooffice_storage::{
    Baseline, Candidate, CommitPort, Fingerprint, InspectOutcome, LeaseObservation, PublishGuard,
    PublishOutcome, ReadBackOutcome, StageOutcome, Staged, SyncOutcome, TargetIdentity,
    TargetObservation,
};

pub fn binding() -> IntentBinding {
    IntentBinding::new(
        b"source-identity",
        b"target-identity",
        b"version-opaque",
        b"confirmed",
    )
    .expect("valid injected binding")
}

pub fn id(name: &str) -> AttemptId {
    AttemptId(name.to_owned())
}
pub fn fingerprint() -> Fingerprint {
    Fingerprint("candidate-fingerprint".to_owned())
}
pub fn candidate_present() -> ReadBackOutcome {
    ReadBackOutcome::Observed(TargetObservation::Present(
        TargetIdentity("slot-inode".into()),
        fingerprint(),
    ))
}

pub struct ScriptedPort {
    pub calls: Vec<(AttemptId, &'static str)>,
    pub candidates: Vec<Candidate>,
    pub stage: Option<StageOutcome>,
    pub inspect: Option<InspectOutcome>,
    pub publish: Option<PublishOutcome>,
    pub sync: Option<SyncOutcome>,
    pub reads: VecDeque<ReadBackOutcome>,
}

impl ScriptedPort {
    pub fn success() -> Self {
        Self {
            calls: Vec::new(),
            candidates: Vec::new(),
            stage: Some(StageOutcome::Persisted(fingerprint())),
            inspect: Some(InspectOutcome::Observed(
                TargetObservation::Absent,
                LeaseObservation::None,
            )),
            publish: Some(PublishOutcome::Published),
            sync: Some(SyncOutcome::Confirmed),
            reads: [candidate_present()].into(),
        }
    }

    pub fn call_names(&self) -> Vec<&'static str> {
        self.calls.iter().map(|(_, name)| *name).collect()
    }
    fn record(&mut self, attempt: &AttemptId, name: &'static str) {
        self.calls.push((attempt.clone(), name));
    }
}

impl CommitPort for ScriptedPort {
    fn stage(&mut self, attempt: &AttemptId, candidate: &Candidate) -> StageOutcome {
        self.record(attempt, "stage");
        self.candidates.push(candidate.clone());
        self.stage.take().expect("one scripted stage")
    }
    fn inspect(&mut self, attempt: &AttemptId) -> InspectOutcome {
        self.record(attempt, "inspect");
        self.inspect.take().expect("one scripted inspect")
    }
    fn publish(
        &mut self,
        attempt: &AttemptId,
        staged: Staged,
        guard: &PublishGuard,
    ) -> PublishOutcome {
        assert_eq!(staged.attempt(), attempt);
        assert_eq!(guard.baseline, Baseline::Absent);
        assert_eq!(guard.lease, None);
        self.record(attempt, "publish");
        self.publish.take().expect("one scripted publish")
    }
    fn sync_after_publish(&mut self, attempt: &AttemptId) -> SyncOutcome {
        self.record(attempt, "sync");
        self.sync.take().expect("one scripted sync")
    }
    fn read_back(&mut self, attempt: &AttemptId) -> ReadBackOutcome {
        self.record(attempt, "read_back");
        self.reads.pop_front().expect("scripted read-back")
    }
    fn discard(&mut self, attempt: &AttemptId, staged: Staged) {
        assert_eq!(staged.attempt(), attempt);
        self.record(attempt, "discard");
    }
}

pub type SharedSlot = Arc<Mutex<Option<Vec<u8>>>>;

// This fake models only one create-only slot. It claims no cross-slot/global
// ownership; the separate Linux probe tests exercise the real adapter.
pub struct SlotPort {
    pub slot: SharedSlot,
    pub inspect_barrier: Option<Arc<Barrier>>,
    staged: Option<(AttemptId, Vec<u8>)>,
}

impl SlotPort {
    pub fn new(slot: SharedSlot) -> Self {
        Self {
            slot,
            inspect_barrier: None,
            staged: None,
        }
    }
}

fn bytes_fingerprint(bytes: &[u8]) -> Fingerprint {
    Fingerprint(bytes.iter().map(|byte| format!("{byte:02X}")).collect())
}

impl CommitPort for SlotPort {
    fn stage(&mut self, attempt: &AttemptId, candidate: &Candidate) -> StageOutcome {
        assert!(self.staged.is_none());
        self.staged = Some((attempt.clone(), candidate.0.clone()));
        StageOutcome::Persisted(bytes_fingerprint(&candidate.0))
    }

    fn inspect(&mut self, _attempt: &AttemptId) -> InspectOutcome {
        let observation = match self.slot.lock().expect("slot lock").as_ref() {
            None => TargetObservation::Absent,
            Some(bytes) => {
                TargetObservation::Present(TargetIdentity("slot".into()), bytes_fingerprint(bytes))
            }
        };
        if let Some(barrier) = &self.inspect_barrier {
            barrier.wait();
        }
        InspectOutcome::Observed(observation, LeaseObservation::None)
    }

    fn publish(
        &mut self,
        attempt: &AttemptId,
        staged: Staged,
        guard: &PublishGuard,
    ) -> PublishOutcome {
        assert_eq!(staged.attempt(), attempt);
        assert_eq!(guard.baseline, Baseline::Absent);
        assert_eq!(guard.lease, None);
        let (owner, bytes) = self.staged.take().expect("staged bytes");
        assert_eq!(&owner, attempt);
        let mut slot = self.slot.lock().expect("slot lock");
        if slot.is_some() {
            return PublishOutcome::Refused(nekooffice_storage::RefusalReason::AlreadyExists);
        }
        *slot = Some(bytes);
        PublishOutcome::Published
    }

    fn sync_after_publish(&mut self, _attempt: &AttemptId) -> SyncOutcome {
        SyncOutcome::Confirmed
    }

    fn read_back(&mut self, _attempt: &AttemptId) -> ReadBackOutcome {
        let slot = self.slot.lock().expect("slot lock");
        ReadBackOutcome::Observed(match slot.as_ref() {
            None => TargetObservation::Absent,
            Some(bytes) => {
                TargetObservation::Present(TargetIdentity("slot".into()), bytes_fingerprint(bytes))
            }
        })
    }

    fn discard(&mut self, attempt: &AttemptId, staged: Staged) {
        assert_eq!(staged.attempt(), attempt);
        let (owner, _) = self.staged.take().expect("only this port's stage");
        assert_eq!(&owner, attempt);
    }
}
