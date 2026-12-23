use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::ThreadId;

use nekooffice_migration::migration_intent::{
    AttemptId, CancelFlag, MarkerFileBytes, MarkerInspectOutcome, MarkerSlotFailure,
    MarkerSlotPort, MarkerSlotRequest, MigrationIntentBinding,
};
use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, StartupEnvironment, plan_from_environment,
};
use nekooffice_storage::{
    Baseline, Candidate, CommitPort, Fingerprint, InspectOutcome, LeaseObservation, PublishGuard,
    PublishOutcome, ReadBackOutcome, StageOutcome, Staged, SyncOutcome, TargetIdentity,
    TargetObservation,
};

pub const TEST_BASE: &str = "/fixture-root/nko129-private";

pub fn preflight_for(base: &str) -> Preflight {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from(base)),
        home: None,
    });
    Preflight::from_plan(&plan).expect("valid preflight fixture")
}

pub fn preflight_for_raw(base: &[u8]) -> Preflight {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from_vec(base.to_vec())),
        home: None,
    });
    Preflight::from_plan(&plan).expect("valid preflight fixture")
}

pub fn outcome(id: &'static str, status: CandidateStatus) -> CandidateOutcome {
    CandidateOutcome { id, status }
}

pub fn legacy_only() -> Vec<CandidateOutcome> {
    let preflight = preflight_for(TEST_BASE);
    preflight
        .targets()
        .into_iter()
        .zip([
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
        ])
        .map(|(target, status)| outcome(target.id, status))
        .collect()
}

pub fn binding_for(base: &str, generation: u64, epoch: u64) -> MigrationIntentBinding {
    let preflight = preflight_for(base);
    MigrationIntentBinding::from_checked_legacy(
        &preflight,
        &legacy_only_for(&preflight),
        generation,
        epoch,
    )
    .expect("valid binding fixture")
}

pub fn legacy_only_for(preflight: &Preflight) -> Vec<CandidateOutcome> {
    preflight
        .targets()
        .into_iter()
        .zip([
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
        ])
        .map(|(target, status)| outcome(target.id, status))
        .collect()
}

pub fn binding() -> MigrationIntentBinding {
    binding_for(TEST_BASE, 3, 7)
}

pub fn other_binding() -> MigrationIntentBinding {
    binding_for("/fixture-root/other-private", 1, 1)
}

pub fn id(name: &str) -> AttemptId {
    AttemptId(name.to_owned())
}

pub fn present_bytes(bytes: impl Into<Vec<u8>>) -> MarkerInspectOutcome {
    MarkerInspectOutcome::Present(
        MarkerFileBytes::new(bytes.into()).expect("bounded fixture bytes"),
    )
}

pub fn candidate_fingerprint() -> Fingerprint {
    Fingerprint("candidate".to_owned())
}

pub struct FakeState {
    pub bind_calls: usize,
    pub slot_inspect_calls: usize,
    pub slot_bind_threads: Vec<ThreadId>,
    pub slot_inspect_threads: Vec<ThreadId>,
    pub commit_calls: Vec<(AttemptId, &'static str)>,
    pub commit_threads: Vec<ThreadId>,
    pub candidates: Vec<Vec<u8>>,
    pub staged: Option<(AttemptId, Vec<u8>)>,
    pub stage: Option<StageOutcome>,
    pub inner_inspect: Option<InspectOutcome>,
    pub publish: Option<PublishOutcome>,
    pub sync: Option<SyncOutcome>,
    pub reads: VecDeque<ReadBackOutcome>,
    pub slot_inspects: VecDeque<Result<MarkerInspectOutcome, MarkerSlotFailure>>,
    pub bind_failure: Option<MarkerSlotFailure>,
    pub cancel: Option<CancelFlag>,
    pub cancel_after_stage: bool,
    pub cancel_after_publish: bool,
}

impl FakeState {
    pub fn success() -> Self {
        Self {
            bind_calls: 0,
            slot_inspect_calls: 0,
            slot_bind_threads: Vec::new(),
            slot_inspect_threads: Vec::new(),
            commit_calls: Vec::new(),
            commit_threads: Vec::new(),
            candidates: Vec::new(),
            staged: None,
            stage: Some(StageOutcome::Persisted(candidate_fingerprint())),
            inner_inspect: Some(InspectOutcome::Observed(
                TargetObservation::Absent,
                LeaseObservation::None,
            )),
            publish: Some(PublishOutcome::Published),
            sync: Some(SyncOutcome::Confirmed),
            reads: [ReadBackOutcome::Observed(TargetObservation::Present(
                TargetIdentity("slot".to_owned()),
                candidate_fingerprint(),
            ))]
            .into(),
            slot_inspects: VecDeque::new(),
            bind_failure: None,
            cancel: None,
            cancel_after_stage: false,
            cancel_after_publish: false,
        }
    }
}

pub struct FakeSlotPort {
    shared: Arc<Mutex<FakeState>>,
}

impl FakeSlotPort {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Mutex::new(FakeState::success())),
        }
    }

    pub fn state(&self) -> MutexGuard<'_, FakeState> {
        self.shared.lock().expect("fake state lock")
    }

    pub fn push_slot_inspect(&self, outcome: Result<MarkerInspectOutcome, MarkerSlotFailure>) {
        self.state().slot_inspects.push_back(outcome);
    }

    pub fn commit_call_names(&self) -> Vec<&'static str> {
        self.state()
            .commit_calls
            .iter()
            .map(|(_, name)| *name)
            .collect()
    }
}

impl MarkerSlotPort for FakeSlotPort {
    fn bind_commit_port(
        &self,
        _request: &MarkerSlotRequest,
    ) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure> {
        let mut state = self.shared.lock().expect("fake state lock");
        state.bind_calls += 1;
        state.slot_bind_threads.push(std::thread::current().id());
        if let Some(failure) = state.bind_failure {
            return Err(failure);
        }
        drop(state);
        Ok(Box::new(FakeCommitPort {
            shared: self.shared.clone(),
        }))
    }

    fn inspect(
        &self,
        _request: &MarkerSlotRequest,
    ) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
        let mut state = self.shared.lock().expect("fake state lock");
        state.slot_inspect_calls += 1;
        state.slot_inspect_threads.push(std::thread::current().id());
        state
            .slot_inspects
            .pop_front()
            .unwrap_or(Err(MarkerSlotFailure::Unavailable))
    }
}

struct FakeCommitPort {
    shared: Arc<Mutex<FakeState>>,
}

impl FakeCommitPort {
    fn record(state: &mut FakeState, attempt: &AttemptId, name: &'static str) {
        state.commit_calls.push((attempt.clone(), name));
        state.commit_threads.push(std::thread::current().id());
    }
}

impl CommitPort for FakeCommitPort {
    fn stage(&mut self, attempt: &AttemptId, candidate: &Candidate) -> StageOutcome {
        let mut state = self.shared.lock().expect("fake state lock");
        Self::record(&mut state, attempt, "stage");
        state.candidates.push(candidate.0.clone());
        state.staged = Some((attempt.clone(), candidate.0.clone()));
        let outcome = state.stage.take().expect("one scripted stage");
        if state.cancel_after_stage
            && let Some(flag) = &state.cancel
        {
            flag.cancel();
        }
        outcome
    }

    fn inspect(&mut self, attempt: &AttemptId) -> InspectOutcome {
        let mut state = self.shared.lock().expect("fake state lock");
        Self::record(&mut state, attempt, "inspect");
        state
            .inner_inspect
            .take()
            .expect("one scripted inner inspect")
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
        let mut state = self.shared.lock().expect("fake state lock");
        Self::record(&mut state, attempt, "publish");
        let (owner, _bytes) = state.staged.take().expect("staged candidate");
        assert_eq!(&owner, attempt);
        let outcome = state.publish.take().expect("one scripted publish");
        if state.cancel_after_publish
            && let Some(flag) = &state.cancel
        {
            flag.cancel();
        }
        outcome
    }

    fn sync_after_publish(&mut self, attempt: &AttemptId) -> SyncOutcome {
        let mut state = self.shared.lock().expect("fake state lock");
        Self::record(&mut state, attempt, "sync");
        state.sync.take().expect("one scripted sync")
    }

    fn read_back(&mut self, attempt: &AttemptId) -> ReadBackOutcome {
        let mut state = self.shared.lock().expect("fake state lock");
        Self::record(&mut state, attempt, "read_back");
        state.reads.pop_front().expect("one scripted read-back")
    }

    fn discard(&mut self, attempt: &AttemptId, staged: Staged) {
        assert_eq!(staged.attempt(), attempt);
        let mut state = self.shared.lock().expect("fake state lock");
        Self::record(&mut state, attempt, "discard");
        let (owner, _) = state.staged.take().expect("staged candidate to discard");
        assert_eq!(&owner, attempt);
    }
}
