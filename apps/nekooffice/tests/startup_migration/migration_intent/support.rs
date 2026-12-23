use super::super::*;
use super::wait_present;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nekooffice_migration::migration_intent::{
    MIGRATION_MARKER_LEAF, MarkerFileBytes, MarkerInspectOutcome, MarkerSlotFailure,
    MarkerSlotPort, MarkerSlotRequest, MigrationIntentBinding, MigrationIntentOutcome,
};
use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, StartupEnvironment, StartupPlan, plan_from_environment,
};
use nekooffice_platform::LinuxMarkerSlotPort;

pub(super) const INTENT_ACTION: &str = "id:migration-intent-action";
pub(super) const INTENT_ACTION_TEXT: &str = "Record migration intent…";
pub(super) const CONFIRM_PANEL: &str = "id:migration-intent-confirm-panel";
pub(super) const CONFIRM_TITLE: &str = "id:migration-intent-confirm-title";
pub(super) const CONFIRM_NOTE: &str = "id:migration-intent-confirm-note";
pub(super) const SOURCE_LABEL: &str = "id:migration-intent-source-label";
pub(super) const SOURCE: &str = "id:migration-intent-source";
pub(super) const TARGET_LABEL: &str = "id:migration-intent-target-label";
pub(super) const TARGET: &str = "id:migration-intent-target";
pub(super) const MARKER_LABEL: &str = "id:migration-intent-marker-label";
pub(super) const MARKER: &str = "id:migration-intent-marker";
pub(super) const IMPACT: &str = "id:migration-intent-impact";
pub(super) const CONFIRM_BUTTON: &str = "id:migration-intent-confirm";
pub(super) const CONFIRM_CANCEL: &str = "id:migration-intent-confirm-cancel";
pub(super) const CONFIRM_CLOSE: &str = "id:data-location-close";
pub(super) const RUNNING_PANEL: &str = "id:migration-intent-running-panel";
pub(super) const RUNNING_TITLE: &str = "id:migration-intent-running-title";
pub(super) const RUNNING_MESSAGE: &str = "id:migration-intent-running-message";
pub(super) const RUNNING_NOTE: &str = "id:migration-intent-running-note";
pub(super) const RUNNING_CANCEL: &str = "id:migration-intent-running-cancel";
pub(super) const RUNNING_CLOSE: &str = "id:migration-intent-running-close";
pub(super) const OUTCOME_PANEL: &str = "id:migration-intent-outcome-panel";
pub(super) const OUTCOME_TITLE: &str = "id:migration-intent-outcome-title";
pub(super) const OUTCOME_MESSAGE: &str = "id:migration-intent-outcome-message";
pub(super) const RECHECK: &str = "id:migration-intent-recheck";
pub(super) const OUTCOME_CLOSE: &str = "id:migration-intent-close";
pub(super) const PREVIEW_ACTION: &str = "id:legacy-preview-action";
pub(super) const PREVIEW_PANEL: &str = "id:legacy-preview-panel";
pub(super) const CREATE_ACTION: &str = "id:create-empty-root";
pub(super) const OBSERVE_ACTION: &str = "id:observe-existing-root";
pub(super) const DATA_LOCATION_PANEL: &str = "id:data-location-panel";

pub(super) const CONFIRM_TITLE_TEXT: &str = "Record migration intent";
pub(super) const CONFIRM_NOTE_TEXT: &str = "This creates only a pending migration intent marker. No data is copied and no folder is verified, selected, or migrated.";
pub(super) const SOURCE_LABEL_TEXT: &str = "Legacy folder (unverified)";
pub(super) const TARGET_LABEL_TEXT: &str = "Proposed location (absent)";
pub(super) const MARKER_LABEL_TEXT: &str =
    "Pending migration intent marker (absent; to be created)";
pub(super) const IMPACT_TEXT: &str = "Only the pending migration intent marker will be created. No migration data is copied; no folder is verified, selected, or changed; no settings, documents, or services are opened.";
pub(super) const RUNNING_TITLE_TEXT: &str = "Recording migration intent";
pub(super) const RUNNING_MESSAGE_TEXT: &str = "Creating the pending migration intent marker…";
pub(super) const RUNNING_CANCEL_MESSAGE_TEXT: &str =
    "Cancellation requested; waiting for the intent operation to stop…";
pub(super) const RUNNING_NOTE_TEXT: &str = "Closing returns to Home; the write already in progress is not interrupted and its late result is discarded.";
pub(super) const RECORDED_TITLE: &str = "Migration intent recorded";
pub(super) const RECORDED_MESSAGE: &str = "A pending migration intent marker was recorded. No data has been copied, no folder has been verified, and no migration has started. Reconciliation is required before any migration.";
pub(super) const NOT_RECORDED_TITLE: &str = "Migration intent not recorded";
pub(super) const NOT_CONFIRMED_TITLE: &str = "Migration intent not confirmed";

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

pub(super) struct Fixture {
    root: PathBuf,
}

impl Fixture {
    pub(super) fn new(label: &str) -> Self {
        let raw_base = fixture_base();
        fs::create_dir_all(&raw_base).expect("create fixture base");
        let raw_base = fs::canonicalize(&raw_base).expect("canonicalize fixture base");
        for _ in 0..100 {
            let root = raw_base.join(format!(
                "nko-migration-intent-{label}-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("system time")
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Self { root },
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create fixture {root:?}: {error}"),
            }
        }
        panic!("could not create exclusive fixture directory");
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn base(&self, name: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::create_dir(&path).expect("create fixture base");
        path
    }

    pub(super) fn raw_base(&self, name: &[u8]) -> PathBuf {
        let mut bytes = self.root.as_os_str().as_bytes().to_vec();
        bytes.push(b'/');
        bytes.extend_from_slice(name);
        let path = PathBuf::from(OsString::from_vec(bytes));
        fs::create_dir(&path).expect("create raw fixture base");
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn fixture_base() -> PathBuf {
    let base = if let Some(path) = std::env::var_os("CARGO_TARGET_TMPDIR") {
        PathBuf::from(path).join("nko-migration-intent-app")
    } else if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        PathBuf::from(path).join("nko-migration-intent-app")
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src-tauri/target/nko-migration-intent-app")
    };
    if base.is_absolute() {
        base
    } else {
        std::env::current_dir().expect("current dir").join(base)
    }
}

pub(super) fn plan_for_base(base: &Path) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(base.as_os_str().to_os_string()),
        home: None,
    });
    assert!(plan.configuration_failure.is_none(), "valid fixture plan");
    plan
}

pub(super) fn plan_for_raw_base(base: &[u8]) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from_vec(base.to_vec())),
        home: None,
    });
    assert!(
        plan.configuration_failure.is_none(),
        "valid raw fixture plan"
    );
    plan
}

pub(super) fn expected_binding(
    plan: &StartupPlan,
    generation: u64,
    epoch: u64,
) -> MigrationIntentBinding {
    let preflight = Preflight::from_plan(plan).expect("valid preflight fixture");
    let outcomes: Vec<CandidateOutcome> = preflight
        .targets()
        .into_iter()
        .zip([
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
        ])
        .map(|(target, status)| CandidateOutcome {
            id: target.id,
            status,
        })
        .collect();
    MigrationIntentBinding::from_checked_legacy(&preflight, &outcomes, generation, epoch)
        .expect("valid migration intent binding fixture")
}

pub(super) fn marker_path(base: &Path) -> PathBuf {
    base.join(MIGRATION_MARKER_LEAF)
}

pub(super) fn encode_marker_record(plan: &StartupPlan, generation: u64, epoch: u64) -> Vec<u8> {
    expected_binding(plan, generation, epoch).record_bytes()
}

pub(super) fn other_record_bytes(base_leaf: &str) -> Vec<u8> {
    let mut bytes = b"/tmp/nko-intent-other-".to_vec();
    bytes.extend_from_slice(base_leaf.as_bytes());
    let plan = plan_for_raw_base(&bytes);
    encode_marker_record(&plan, 1, 2)
}

pub(super) fn present(
    bytes: impl Into<Vec<u8>>,
) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
    Ok(MarkerInspectOutcome::Present(
        MarkerFileBytes::new(bytes.into()).expect("bounded marker fixture bytes"),
    ))
}

pub(super) fn absent() -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
    Ok(MarkerInspectOutcome::Absent)
}

pub(super) fn failed(
    failure: MarkerSlotFailure,
) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
    Err(failure)
}

pub(super) enum BindStep {
    Delegate,
    Fail(MarkerSlotFailure),
    Panic,
    BlockedDelegate {
        gate: Arc<CallGate>,
    },
    BlockedFail {
        gate: Arc<CallGate>,
        failure: MarkerSlotFailure,
    },
    BlockedPanic {
        gate: Arc<CallGate>,
    },
}

pub(super) enum InspectStep {
    Delegate,
    Outcome(Result<MarkerInspectOutcome, MarkerSlotFailure>),
    Blocked {
        gate: Arc<CallGate>,
        outcome: Result<MarkerInspectOutcome, MarkerSlotFailure>,
    },
}

struct SlotState {
    bind_steps: VecDeque<BindStep>,
    inspect_steps: VecDeque<InspectStep>,
    bind_requests: Vec<MarkerSlotRequest>,
    inspect_requests: Vec<MarkerSlotRequest>,
    bind_threads: Vec<ThreadId>,
    inspect_threads: Vec<ThreadId>,
    ready: Arc<Condvar>,
}

pub(super) struct FakeMarkerSlotPort {
    inner: LinuxMarkerSlotPort,
    state: Arc<Mutex<SlotState>>,
}

impl FakeMarkerSlotPort {
    pub(super) fn new(bind_steps: Vec<BindStep>, inspect_steps: Vec<InspectStep>) -> Arc<Self> {
        Arc::new(Self {
            inner: LinuxMarkerSlotPort::new(),
            state: Arc::new(Mutex::new(SlotState {
                bind_steps: bind_steps.into(),
                inspect_steps: inspect_steps.into(),
                bind_requests: Vec::new(),
                inspect_requests: Vec::new(),
                bind_threads: Vec::new(),
                inspect_threads: Vec::new(),
                ready: Arc::new(Condvar::new()),
            })),
        })
    }

    pub(super) fn bind_count(&self) -> usize {
        self.state.lock().expect("slot lock").bind_requests.len()
    }

    pub(super) fn inspect_count(&self) -> usize {
        self.state.lock().expect("slot lock").inspect_requests.len()
    }

    pub(super) fn bind_bases(&self) -> Vec<Vec<u8>> {
        self.state
            .lock()
            .expect("slot lock")
            .bind_requests
            .iter()
            .map(|request| request.base().as_bytes().to_vec())
            .collect()
    }

    pub(super) fn inspect_bases(&self) -> Vec<Vec<u8>> {
        self.state
            .lock()
            .expect("slot lock")
            .inspect_requests
            .iter()
            .map(|request| request.base().as_bytes().to_vec())
            .collect()
    }

    pub(super) fn bind_threads(&self) -> Vec<ThreadId> {
        self.state.lock().expect("slot lock").bind_threads.clone()
    }

    pub(super) fn inspect_threads(&self) -> Vec<ThreadId> {
        self.state
            .lock()
            .expect("slot lock")
            .inspect_threads
            .clone()
    }

    pub(super) fn wait_bind_calls(&self, expected: usize, timeout: Duration) -> bool {
        self.wait_calls(expected, timeout, true)
    }

    pub(super) fn wait_inspect_calls(&self, expected: usize, timeout: Duration) -> bool {
        self.wait_calls(expected, timeout, false)
    }

    fn wait_calls(&self, expected: usize, timeout: Duration, bind: bool) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().expect("slot lock");
        loop {
            let count = if bind {
                state.bind_requests.len()
            } else {
                state.inspect_requests.len()
            };
            if count >= expected {
                return true;
            }
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let ready = Arc::clone(&state.ready);
            let (guard, result) = ready.wait_timeout(state, left).expect("slot wait");
            state = guard;
            if result.timed_out() && count < expected {
                return false;
            }
        }
    }
}

impl MarkerSlotPort for FakeMarkerSlotPort {
    fn bind_commit_port(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<Box<dyn nekooffice_migration::persisted_intent::CommitPort + Send>, MarkerSlotFailure>
    {
        let step = {
            let mut state = self.state.lock().expect("slot lock");
            state.bind_requests.push(request.clone());
            state.bind_threads.push(std::thread::current().id());
            state.ready.notify_all();
            state
                .bind_steps
                .pop_front()
                .unwrap_or(BindStep::Fail(MarkerSlotFailure::Unavailable))
        };
        match step {
            BindStep::Delegate => self.inner.bind_commit_port(request),
            BindStep::Fail(failure) => Err(failure),
            BindStep::Panic => panic!("scripted marker slot bind panic"),
            BindStep::BlockedDelegate { gate } => {
                gate.enter_and_wait();
                self.inner.bind_commit_port(request)
            }
            BindStep::BlockedFail { gate, failure } => {
                gate.enter_and_wait();
                Err(failure)
            }
            BindStep::BlockedPanic { gate } => {
                gate.enter_and_wait();
                panic!("scripted blocked marker slot bind panic")
            }
        }
    }

    fn inspect(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
        let step = {
            let mut state = self.state.lock().expect("slot lock");
            state.inspect_requests.push(request.clone());
            state.inspect_threads.push(std::thread::current().id());
            state.ready.notify_all();
            state
                .inspect_steps
                .pop_front()
                .unwrap_or(InspectStep::Delegate)
        };
        match step {
            InspectStep::Delegate => self.inner.inspect(request),
            InspectStep::Outcome(outcome) => outcome,
            InspectStep::Blocked { gate, outcome } => {
                gate.enter_and_wait();
                outcome
            }
        }
    }
}

pub(super) fn slot_port_arc(port: &Arc<FakeMarkerSlotPort>) -> Arc<dyn MarkerSlotPort> {
    port.clone()
}

pub(super) fn props_with_marker(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    port: &Arc<FakeMarkerSlotPort>,
) -> AppProps {
    AppProps::new(plan, probe_arc(probe)).with_marker_slot(slot_port_arc(port))
}

pub(super) fn props_with_generation(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    generation: u64,
    port: &Arc<FakeMarkerSlotPort>,
) -> AppProps {
    AppProps::with_initial_generation(plan, probe_arc(probe), generation)
        .with_marker_slot(slot_port_arc(port))
}

pub(super) fn props_with_intent_seed(
    plan: StartupPlan,
    probe: &Arc<ScriptedProbe>,
    seed: u64,
    port: &Arc<FakeMarkerSlotPort>,
) -> AppProps {
    props_with_marker(plan, probe, port).with_migration_intent_ticket_seed(seed)
}

pub(super) fn legacy_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
    ]
}

pub(super) fn marker_present_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Present),
    ]
}

pub(super) fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected}"),
    )
}

pub(super) fn open_intent_ready(app: &mut Headless) -> Result<(), String> {
    open_panel(app)?;
    wait_status(app, "nekooffice", "absent")?;
    wait_status(app, "dev.nekowite.app", "present-unverified")?;
    wait_status(app, "nekooffice.migration", "absent")?;
    wait_summary(app, LEGACY_MIGRATION_SUMMARY)?;
    wait_present(app, INTENT_ACTION)?;
    wait_text(app, INTENT_ACTION, INTENT_ACTION_TEXT)?;
    Ok(())
}

pub(super) fn open_intent_confirm(app: &mut Headless) -> Result<(), String> {
    open_intent_ready(app)?;
    app.press(INTENT_ACTION)?;
    wait_present(app, CONFIRM_PANEL)?;
    Ok(())
}

/// Reopen the check and retry whenever a prior worker still holds the shared
/// lease until a fresh legacy-only intent action appears.
pub(super) fn open_intent_check_after_release(app: &mut Headless) -> Result<(), String> {
    open_panel(app)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if app.screen().matches(INTENT_ACTION)?
            && view_text(app, INTENT_ACTION) == INTENT_ACTION_TEXT
        {
            return Ok(());
        }
        let busy = view_text(app, "id:data-location-detail-nekooffice") == BUSY_DETAIL;
        if busy {
            app.press("id:data-location-retry")?;
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for intent action; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

pub(super) fn wait_outcome(
    app: &mut Headless,
    expected_title: &str,
    expected_message: &str,
) -> Result<(), String> {
    wait_present(app, OUTCOME_PANEL)?;
    wait_text(app, OUTCOME_TITLE, expected_title)?;
    wait_text(app, OUTCOME_MESSAGE, expected_message)
}

pub(super) fn assert_no_no_marker_claim(message: &str, context: &str) {
    let lower = message.to_ascii_lowercase();
    for phrase in [
        "no marker was created",
        "no marker created",
        "did not create",
    ] {
        assert!(
            !lower.contains(phrase),
            "{context} must not claim no marker: {message}"
        );
    }
}

pub(super) fn outcome_variant_message(outcome: MigrationIntentOutcome) -> &'static str {
    outcome.message()
}

pub(super) fn assert_marker_absent(base: &Path) {
    assert!(
        fs::symlink_metadata(marker_path(base)).is_err(),
        "marker must not exist for {base:?}"
    );
}

pub(super) fn marker_leaf() -> &'static str {
    MIGRATION_MARKER_LEAF
}
