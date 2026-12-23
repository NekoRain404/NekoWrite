use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::{Arc, Mutex, MutexGuard};

use nekooffice_migration::migration_intent::{
    MIGRATION_INTENT_CONFIRMATION_VERSION, MarkerFileBytes, MarkerInspectOutcome,
    MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
};
use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::reconciliation::PendingMigrationBinding;
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, StartupEnvironment, plan_from_environment,
};
use nekooffice_storage::CommitPort;

pub const TEST_BASE: &str = "/fixture-root/nko129-pending-private";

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

pub fn pending_outcomes_for(
    preflight: &Preflight,
    new_status: CandidateStatus,
    legacy_status: CandidateStatus,
) -> Vec<CandidateOutcome> {
    let targets = preflight.targets();
    assert_eq!(targets.len(), 3);
    vec![
        outcome(targets[0].id, new_status),
        outcome(targets[1].id, legacy_status),
        outcome(targets[2].id, CandidateStatus::PresentUnverified),
    ]
}

pub fn pending_outcomes(preflight: &Preflight) -> Vec<CandidateOutcome> {
    pending_outcomes_for(
        preflight,
        CandidateStatus::Absent,
        CandidateStatus::PresentUnverified,
    )
}

pub fn pending_binding_for(base: &str, generation: u64, epoch: u64) -> PendingMigrationBinding {
    let preflight = preflight_for(base);
    PendingMigrationBinding::from_checked_pending(
        &preflight,
        &pending_outcomes(&preflight),
        generation,
        epoch,
    )
    .expect("valid pending binding fixture")
}

pub fn pending_binding_for_raw(
    base: &[u8],
    generation: u64,
    epoch: u64,
) -> PendingMigrationBinding {
    let preflight = preflight_for_raw(base);
    PendingMigrationBinding::from_checked_pending(
        &preflight,
        &pending_outcomes(&preflight),
        generation,
        epoch,
    )
    .expect("valid pending binding fixture")
}

pub fn raw_record_parts(
    schema: u16,
    kind: u8,
    flags: u8,
    source: &[u8],
    target: &[u8],
    confirmation: &[u8],
) -> Vec<u8> {
    let mut record = b"NKOMARK\0".to_vec();
    record.extend_from_slice(&schema.to_be_bytes());
    record.push(kind);
    record.push(flags);
    for field in [source, target, confirmation] {
        let length = u32::try_from(field.len()).expect("bounded fixture field");
        record.extend_from_slice(&length.to_be_bytes());
        record.extend_from_slice(field);
    }
    record
}

pub fn raw_record(source: &[u8], target: &[u8], confirmation: &[u8]) -> Vec<u8> {
    raw_record_parts(1, 1, 0, source, target, confirmation)
}

pub fn matching_record(binding: &PendingMigrationBinding) -> Vec<u8> {
    raw_record(
        binding.source_raw().as_bytes(),
        binding.target_raw().as_bytes(),
        MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes(),
    )
}

pub fn record_for(source: &[u8], target: &[u8]) -> Vec<u8> {
    raw_record(
        source,
        target,
        MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes(),
    )
}

pub fn present_bytes(bytes: impl Into<Vec<u8>>) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
    Ok(MarkerInspectOutcome::Present(
        MarkerFileBytes::new(bytes.into()).expect("bounded fixture bytes"),
    ))
}

pub struct FakeState {
    pub inspect_calls: usize,
    pub bind_calls: usize,
    pub requests: Vec<MarkerSlotRequest>,
    pub responses: VecDeque<Result<MarkerInspectOutcome, MarkerSlotFailure>>,
}

impl FakeState {
    pub fn total_calls(&self) -> usize {
        self.inspect_calls + self.bind_calls
    }
}

pub struct FakeMarkerSlotPort {
    shared: Arc<Mutex<FakeState>>,
}

impl FakeMarkerSlotPort {
    pub fn with_response(response: Result<MarkerInspectOutcome, MarkerSlotFailure>) -> Self {
        let mut responses = VecDeque::new();
        responses.push_back(response);
        Self {
            shared: Arc::new(Mutex::new(FakeState {
                inspect_calls: 0,
                bind_calls: 0,
                requests: Vec::new(),
                responses,
            })),
        }
    }

    pub fn state(&self) -> MutexGuard<'_, FakeState> {
        self.shared.lock().expect("fake state lock")
    }
}

impl MarkerSlotPort for FakeMarkerSlotPort {
    fn bind_commit_port(
        &self,
        _request: &MarkerSlotRequest,
    ) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure> {
        let mut state = self.shared.lock().expect("fake state lock");
        state.bind_calls += 1;
        Err(MarkerSlotFailure::Unavailable)
    }

    fn inspect(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
        let mut state = self.shared.lock().expect("fake state lock");
        state.inspect_calls += 1;
        state.requests.push(request.clone());
        state
            .responses
            .pop_front()
            .unwrap_or(Err(MarkerSlotFailure::Unavailable))
    }
}
