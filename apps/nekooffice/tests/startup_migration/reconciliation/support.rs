use super::super::*;
use super::wait_present;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use nekooffice_app::AppProps;
use nekooffice_migration::migration_intent::{
    MarkerFileBytes, MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
    MigrationIntentBinding,
};
use nekooffice_migration::preflight::{MIGRATION_MARKER_ID, Preflight};
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID,
    StartupEnvironment, StartupPlan, plan_from_environment,
};

pub(super) const ACTION: &str = "id:reconciliation-action";
pub(super) const ACTION_TEXT: &str = "Review pending migration intent (read-only)";
pub(super) const PANEL: &str = "id:reconciliation-panel";
pub(super) const TITLE: &str = "id:reconciliation-title";
pub(super) const NOTE: &str = "id:reconciliation-note";
pub(super) const CURRENT_SOURCE_LABEL: &str = "id:reconciliation-current-source-label";
pub(super) const CURRENT_SOURCE: &str = "id:reconciliation-current-source";
pub(super) const CURRENT_TARGET_LABEL: &str = "id:reconciliation-current-target-label";
pub(super) const CURRENT_TARGET: &str = "id:reconciliation-current-target";
pub(super) const MARKER_LABEL: &str = "id:reconciliation-marker-label";
pub(super) const MARKER_PATH: &str = "id:reconciliation-marker-path";
pub(super) const RUNNING_PANEL: &str = "id:reconciliation-running-panel";
pub(super) const RUNNING_MESSAGE: &str = "id:reconciliation-running-message";
pub(super) const RUNNING_NOTE: &str = "id:reconciliation-running-note";
pub(super) const RUNNING_CLOSE: &str = "id:reconciliation-running-close";
pub(super) const OUTCOME_PANEL: &str = "id:reconciliation-outcome-panel";
pub(super) const STATUS: &str = "id:reconciliation-status";
pub(super) const RECHECK: &str = "id:reconciliation-recheck";
pub(super) const CLOSE: &str = "id:reconciliation-close";
pub(super) const RECORD_SOURCE_LABEL: &str = "id:reconciliation-record-source-label";
pub(super) const RECORD_SOURCE: &str = "id:reconciliation-record-source";
pub(super) const RECORD_TARGET_LABEL: &str = "id:reconciliation-record-target-label";
pub(super) const RECORD_TARGET: &str = "id:reconciliation-record-target";
pub(super) const RECORD_FORMAT: &str = "id:reconciliation-record-format";
pub(super) const RECORD_CONFIRMATION: &str = "id:reconciliation-record-confirmation";
pub(super) const DATA_LOCATION_PANEL: &str = "id:data-location-panel";

pub(super) const TITLE_TEXT: &str = "Pending migration intent (read-only)";
pub(super) const NOTE_TEXT: &str = "Read-only review of the pending migration intent marker. Nothing is migrated, verified, overwritten, or deleted.";
pub(super) const CURRENT_SOURCE_LABEL_TEXT: &str = "Current legacy location (unverified)";
pub(super) const CURRENT_TARGET_LABEL_TEXT: &str = "Current proposed location";
pub(super) const MARKER_LABEL_TEXT: &str = "Pending migration intent marker";
pub(super) const RUNNING_MESSAGE_TEXT: &str =
    "Reading the pending migration intent marker (read-only)…";
pub(super) const RUNNING_NOTE_TEXT: &str = "Closing returns to Home; the read already in progress is not interrupted and its late result is discarded.";
pub(super) const RECORD_SOURCE_LABEL_TEXT: &str = "Recorded legacy source";
pub(super) const RECORD_TARGET_LABEL_TEXT: &str = "Recorded proposed target";
pub(super) const RECORD_FORMAT_TEXT: &str = "Record format: pending_migration_intent schema 1";
pub(super) const RECORD_CONFIRMATION_TEXT: &str =
    "Confirmation version: nko129-record-migration-intent-v1";
pub(super) const RECHECK_TEXT: &str = "Check data locations";
pub(super) const CLOSE_TEXT: &str = "Close";

pub(super) const MATCHES_CURRENT_TEXT: &str = "The pending migration intent record is well-formed and references the locations checked in this review. This read-only review does not verify either location, does not make either root migratable or verified, and does not authorize migration. No migration has been performed.";
pub(super) const DIFFERENT_TEXT: &str = "The pending migration intent record is well-formed but references different locations than the current checked locations. This read-only review does not verify either location or authorize migration. Do not migrate from it; reconciliation is still required.";
pub(super) const INVALID_RECORD_TEXT: &str = "The pending migration intent record is invalid, unsupported, or damaged. No migration is authorized.";
pub(super) const MARKER_ABSENT_TEXT: &str =
    "The pending migration intent marker no longer exists. Re-run Check data locations.";
pub(super) const SLOT_UNSAFE_PATH_TEXT: &str =
    "The pending migration intent marker is a symlink or contains a symlink; it was not followed.";
pub(super) const SLOT_NOT_REGULAR_TEXT: &str =
    "The pending migration intent marker is not a regular file.";
pub(super) const SLOT_OVERSIZED_TEXT: &str =
    "The pending migration intent marker is larger than the supported limit.";
pub(super) const SLOT_PERMISSION_DENIED_TEXT: &str =
    "The pending migration intent marker could not be read: permission denied.";
pub(super) const SLOT_UNSUPPORTED_TEXT: &str =
    "The required safe marker open is not supported here; no fallback was attempted.";
pub(super) const SLOT_BASE_MISSING_TEXT: &str = "The marker location no longer exists.";
pub(super) const SLOT_BASE_NOT_DIRECTORY_TEXT: &str = "The marker location is not a directory.";
pub(super) const SLOT_UNAVAILABLE_TEXT: &str =
    "The pending migration intent marker could not be read because of an operating-system error.";
pub(super) const TICKET_EXHAUSTED_TEXT: &str =
    "Could not start the review because the in-memory ticket is exhausted.";
pub(super) const EPOCH_EXHAUSTED_TEXT: &str =
    "Could not start the review because the invalidation epoch is exhausted.";
pub(super) const WORKER_FAILED_TEXT: &str =
    "The review worker stopped unexpectedly. Nothing was migrated, overwritten, or deleted.";

pub(super) fn plan_for_str(base: &str) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from(base)),
        home: None,
    });
    assert!(plan.configuration_failure.is_none(), "valid string plan");
    plan
}

pub(super) fn plan_for_raw(base: &[u8]) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from_vec(base.to_vec())),
        home: None,
    });
    assert!(plan.configuration_failure.is_none(), "valid raw plan");
    plan
}

pub(super) fn current_plan() -> StartupPlan {
    plan_for_str("/tmp/nko-reconciliation-app-xdg")
}

pub(super) fn other_plan() -> StartupPlan {
    plan_for_str("/tmp/nko-reconciliation-other-xdg")
}

pub(super) fn script(new: Outcome, legacy: Outcome, marker: Outcome) -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(new),
        ScriptedCall::Immediate(legacy),
        ScriptedCall::Immediate(marker),
    ]
}

pub(super) fn marker_present_script() -> Vec<ScriptedCall> {
    script(Outcome::Absent, Outcome::Present, Outcome::Present)
}

pub(super) fn record_bytes_for(plan: &StartupPlan) -> Vec<u8> {
    let preflight = Preflight::from_plan(plan).expect("valid preflight fixture");
    let outcomes = vec![
        CandidateOutcome {
            id: NEKOFFICE_CANDIDATE_ID,
            status: CandidateStatus::Absent,
        },
        CandidateOutcome {
            id: LEGACY_CANDIDATE_ID,
            status: CandidateStatus::PresentUnverified,
        },
        CandidateOutcome {
            id: MIGRATION_MARKER_ID,
            status: CandidateStatus::Absent,
        },
    ];
    MigrationIntentBinding::from_checked_legacy(&preflight, &outcomes, 1, 1)
        .expect("valid legacy-only binding")
        .record_bytes()
}

pub(super) type InspectResult = Result<MarkerInspectOutcome, MarkerSlotFailure>;

pub(super) fn present_bytes(bytes: Vec<u8>) -> InspectResult {
    Ok(MarkerInspectOutcome::Present(
        MarkerFileBytes::new(bytes).expect("bounded marker fixture bytes"),
    ))
}

pub(super) fn absent_outcome() -> InspectResult {
    Ok(MarkerInspectOutcome::Absent)
}

pub(super) fn failed_outcome(failure: MarkerSlotFailure) -> InspectResult {
    Err(failure)
}

pub(super) enum InspectStep {
    Result(InspectResult),
    Blocked {
        gate: Arc<CallGate>,
        outcome: InspectResult,
    },
    Panic,
    BlockedPanic {
        gate: Arc<CallGate>,
    },
}

struct SlotState {
    bind_calls: usize,
    inspect_requests: Vec<MarkerSlotRequest>,
    inspect_threads: Vec<ThreadId>,
    inspect_steps: VecDeque<InspectStep>,
}

pub(super) struct FakeSlot {
    state: Mutex<SlotState>,
    ready: Condvar,
}

impl FakeSlot {
    pub(super) fn new(inspect_steps: Vec<InspectStep>) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(SlotState {
                bind_calls: 0,
                inspect_requests: Vec::new(),
                inspect_threads: Vec::new(),
                inspect_steps: inspect_steps.into(),
            }),
            ready: Condvar::new(),
        })
    }

    pub(super) fn bind_count(&self) -> usize {
        self.state.lock().expect("slot lock").bind_calls
    }

    pub(super) fn inspect_count(&self) -> usize {
        self.state.lock().expect("slot lock").inspect_requests.len()
    }

    pub(super) fn inspect_bases(&self) -> Vec<Vec<u8>> {
        use std::os::unix::ffi::OsStrExt;
        self.state
            .lock()
            .expect("slot lock")
            .inspect_requests
            .iter()
            .map(|request| request.base().as_bytes().to_vec())
            .collect()
    }

    pub(super) fn inspect_threads(&self) -> Vec<ThreadId> {
        self.state
            .lock()
            .expect("slot lock")
            .inspect_threads
            .clone()
    }

    pub(super) fn wait_inspect_calls(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().expect("slot lock");
        while state.inspect_requests.len() < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self.ready.wait_timeout(state, left).expect("slot wait");
            state = guard;
            if result.timed_out() && state.inspect_requests.len() < expected {
                return false;
            }
        }
        true
    }
}

impl MarkerSlotPort for FakeSlot {
    fn bind_commit_port(
        &self,
        _request: &MarkerSlotRequest,
    ) -> Result<Box<dyn nekooffice_migration::persisted_intent::CommitPort + Send>, MarkerSlotFailure>
    {
        self.state.lock().expect("slot lock").bind_calls += 1;
        Err(MarkerSlotFailure::Unavailable)
    }

    fn inspect(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
        let step = {
            let mut state = self.state.lock().expect("slot lock");
            state.inspect_requests.push(request.clone());
            state.inspect_threads.push(std::thread::current().id());
            self.ready.notify_all();
            state
                .inspect_steps
                .pop_front()
                .unwrap_or(InspectStep::Result(failed_outcome(
                    MarkerSlotFailure::Unavailable,
                )))
        };
        match step {
            InspectStep::Result(outcome) => outcome,
            InspectStep::Blocked { gate, outcome } => {
                gate.enter_and_wait();
                outcome
            }
            InspectStep::Panic => panic!("scripted marker slot inspect panic"),
            InspectStep::BlockedPanic { gate } => {
                gate.enter_and_wait();
                panic!("scripted blocked marker slot inspect panic")
            }
        }
    }
}

pub(super) fn slot_arc(port: &Arc<FakeSlot>) -> Arc<dyn MarkerSlotPort> {
    port.clone()
}

pub(super) fn props(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    port: &Arc<FakeSlot>,
) -> AppProps {
    AppProps::new(plan, probe_arc(probe)).with_marker_slot(slot_arc(port))
}

pub(super) fn props_seed(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    port: &Arc<FakeSlot>,
    seed: u64,
) -> AppProps {
    props(plan, probe, port).with_migration_intent_ticket_seed(seed)
}

pub(super) fn props_generation(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    port: &Arc<FakeSlot>,
    generation: u64,
) -> AppProps {
    AppProps::with_initial_generation(plan, probe_arc(probe), generation)
        .with_marker_slot(slot_arc(port))
}

pub(super) fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected}"),
    )
}

pub(super) fn open_review_ready(app: &mut Headless) -> Result<(), String> {
    open_panel(app)?;
    wait_status(app, "nekooffice", "absent")?;
    wait_status(app, "dev.nekowite.app", "present-unverified")?;
    wait_status(app, "nekooffice.migration", "present-unverified")?;
    wait_summary(app, RECONCILIATION_SUMMARY)?;
    wait_present(app, ACTION)?;
    wait_text(app, ACTION, ACTION_TEXT)?;
    Ok(())
}

pub(super) fn wait_outcome(app: &mut Headless, expected: &str) -> Result<(), String> {
    wait_present(app, OUTCOME_PANEL)?;
    wait_text(app, STATUS, expected)
}

pub(super) fn reopen_after_release(app: &mut Headless) -> Result<(), String> {
    open_panel(app)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if app.screen().matches(ACTION)? {
            return Ok(());
        }
        let busy = view_text(app, "id:data-location-detail-nekooffice") == BUSY_DETAIL;
        if busy {
            app.press("id:data-location-retry")?;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for review action; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

pub(super) fn assert_no_record_fields(app: &Headless) -> Result<(), String> {
    for selector in [
        RECORD_SOURCE_LABEL,
        RECORD_SOURCE,
        RECORD_TARGET_LABEL,
        RECORD_TARGET,
        RECORD_FORMAT,
        RECORD_CONFIRMATION,
    ] {
        assert!(
            !app.screen().matches(selector)?,
            "{selector} must not exist for non-record outcomes"
        );
    }
    Ok(())
}
