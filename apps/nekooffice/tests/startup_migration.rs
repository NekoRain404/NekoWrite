//! NKO-129 read-only startup data-location panel with the NKO-118 pending
//! migration intent marker: real NSH root injection, ordered three-target
//! probing, frozen summaries, ticket lifecycle, Home/Templates navigation and
//! worker failure behavior.

#![cfg(target_os = "linux")]

use std::collections::VecDeque;
use std::ffi::OsString;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{
    CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupEnvironment, StartupPlan,
    plan_from_environment,
};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_core::MountItem;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "startup_migration/check_locale.rs"]
mod check_locale;
#[path = "startup_migration/diagnostic_copy.rs"]
mod diagnostic_copy;
#[path = "startup_migration/legacy_preview.rs"]
mod legacy_preview;
#[path = "startup_migration/lifecycle.rs"]
mod lifecycle;
#[path = "startup_migration/migration_intent.rs"]
mod migration_intent;
#[path = "startup_migration/panel_states.rs"]
mod panel_states;
#[path = "startup_migration/reconciliation.rs"]
mod reconciliation;
#[path = "startup_migration/root_creation.rs"]
mod root_creation;
#[path = "startup_migration/verified_root.rs"]
mod verified_root;

const ROW_IDS: [&str; 3] = ["nekooffice", "dev.nekowite.app", "nekooffice.migration"];
const MARKER_ID: &str = "nekooffice.migration";
const SUMMARY: &str = "id:data-location-summary";
const CHECKING_SUMMARY: &str = "Checking data locations…";
const INDETERMINATE_SUMMARY: &str = "Cannot determine migration status. Nothing was changed.";
const RECONCILIATION_SUMMARY: &str = "A migration may be unfinished. Reconcile before proceeding.";
const CONFLICT_SUMMARY: &str = "Both locations exist. Verify them before any migration.";
const NEW_LOCATION_SUMMARY: &str = "The proposed location exists and still needs verification.";
const LEGACY_MIGRATION_SUMMARY: &str = "Review migration from the legacy location to the proposed location. Nothing will be copied now.";
const CHECKED_ABSENT_SUMMARY: &str =
    "None of the checked entries were found. Other data may still exist.";
const BUSY_DETAIL: &str = "previous read-only check still finishing";
const OVERFLOW_DETAIL: &str = "ticket generation overflow";

type ObservedTexts = Arc<Mutex<Vec<String>>>;

pub(crate) struct FixedEnglish;

impl SystemLocalePort for FixedEnglish {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse("en").expect("tag"),
        ])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

fn start_headless(props: AppProps) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(
            props.with_system_locale_port(Arc::new(FixedEnglish)),
        ))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn wait_until(
    app: &mut Headless,
    mut condition: impl FnMut(&Headless) -> bool,
    what: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if condition(app) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {what}; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_summary(app: &mut Headless, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, SUMMARY) == expected,
        &format!("summary == {expected}"),
    )
}

fn wait_status(app: &mut Headless, row_id: &str, expected: &str) -> Result<(), String> {
    let selector = format!("id:data-location-status-{row_id}");
    wait_until(
        app,
        |app| view_text(app, &selector) == expected,
        &format!("status {row_id} == {expected}"),
    )
}

fn wait_detail(app: &mut Headless, row_id: &str, expected: &str) -> Result<(), String> {
    let selector = format!("id:data-location-detail-{row_id}");
    wait_until(
        app,
        |app| view_text(app, &selector) == expected,
        &format!("detail {row_id} == {expected}"),
    )
}

fn wait_busy_row(app: &mut Headless, row_id: &str) -> Result<(), String> {
    wait_status(app, row_id, "failed")?;
    wait_detail(app, row_id, BUSY_DETAIL)
}

fn wait_failed_rows(app: &mut Headless, detail: &str) -> Result<(), String> {
    for row_id in ROW_IDS {
        wait_status(app, row_id, "failed")?;
        wait_detail(app, row_id, detail)?;
    }
    Ok(())
}

fn wait_busy_rows(app: &mut Headless) -> Result<(), String> {
    for row_id in ROW_IDS {
        wait_busy_row(app, row_id)?;
    }
    Ok(())
}

fn wait_all_statuses(app: &mut Headless, expected: &str) -> Result<(), String> {
    for row_id in ROW_IDS {
        wait_status(app, row_id, expected)?;
    }
    Ok(())
}

fn retry_until_probe_call(
    app: &mut Headless,
    probe: &ScriptedProbe,
    expected_calls: usize,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        app.press("id:data-location-retry")?;
        if probe.wait_calls(expected_calls, Duration::from_millis(50)) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for probe call {expected_calls}; calls: {}",
                probe.calls()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn observe_texts(app: &mut Headless) -> ObservedTexts {
    let seen: ObservedTexts = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    app.observe(move |step, batch| {
        let mut sink = sink.lock().expect("observe lock");
        for item in &batch.items {
            if let MountItem::Text { text, .. } = item {
                sink.push(format!("{step}: {}", text.text));
            }
        }
    });
    seen
}

// Headless::observe records only the batches applied to the screen. It is
// black-box evidence that stale outcome text never reached the screen; there
// is no Headless hook proving an unpolled task continuation was discarded, so
// these assertions do not claim a zero-race proof of the awaited continuation.
fn assert_history_never_contains(seen: &ObservedTexts, stale: &str) {
    let seen = seen.lock().expect("observe lock");
    assert!(
        !seen.iter().any(|line| line.contains(stale)),
        "stale text {stale:?} reached the screen: {seen:?}"
    );
}

fn wait_gated_worker_pending(
    app: &mut Headless,
    probe: &ScriptedProbe,
    gate: &CallGate,
    expected_calls: usize,
    seen: &ObservedTexts,
    stale: &str,
) -> Result<(), String> {
    retry_until_probe_call(app, probe, expected_calls)?;
    if !gate.wait_entered(Duration::from_secs(5)) {
        return Err(format!(
            "new worker did not enter gate by probe call {expected_calls}; calls: {}",
            probe.calls()
        ));
    }
    app.settle();
    wait_summary(app, CHECKING_SUMMARY)?;
    wait_all_statuses(app, "checking")?;
    assert_history_never_contains(seen, stale);
    Ok(())
}

fn valid_plan() -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from("/tmp/nko129-app-xdg")),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    plan
}

fn expected_paths(base: &str) -> Vec<Vec<u8>> {
    [
        format!("{base}/nekooffice"),
        format!("{base}/dev.nekowite.app"),
        format!("{base}/nekooffice.migration"),
    ]
    .into_iter()
    .map(String::into_bytes)
    .collect()
}

#[derive(Clone, Debug)]
enum Outcome {
    Absent,
    Present,
    Error(String),
    Panic,
}

struct CallGate {
    state: Mutex<GateState>,
    ready: Condvar,
}

struct GateState {
    entered: bool,
    released: bool,
}

impl CallGate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(GateState {
                entered: false,
                released: false,
            }),
            ready: Condvar::new(),
        })
    }

    fn enter_and_wait(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.entered = true;
        self.ready.notify_all();
        while !state.released {
            state = self.ready.wait(state).expect("gate wait");
        }
    }

    fn wait_entered(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().expect("gate lock");
        while !state.entered {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self.ready.wait_timeout(state, left).expect("gate wait");
            state = guard;
            if result.timed_out() && !state.entered {
                return false;
            }
        }
        true
    }

    fn release(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.released = true;
        self.ready.notify_all();
    }
}

// Locals drop in reverse declaration order: tests declare this guard after
// `app`, so a failing assertion releases a parked worker before `app` drops.
struct ReleaseOnDrop(Arc<CallGate>);

impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.release();
    }
}

enum ScriptedCall {
    Immediate(Outcome),
    Blocked {
        gate: Arc<CallGate>,
        outcome: Outcome,
    },
}

struct ProbeState {
    script: Mutex<VecDeque<ScriptedCall>>,
    calls: Mutex<Vec<Vec<u8>>>,
    ready: Condvar,
}

struct ScriptedProbe {
    state: Arc<ProbeState>,
}

impl ScriptedProbe {
    fn new(script: Vec<ScriptedCall>) -> Self {
        Self {
            state: Arc::new(ProbeState {
                script: Mutex::new(script.into()),
                calls: Mutex::new(Vec::new()),
                ready: Condvar::new(),
            }),
        }
    }

    fn calls(&self) -> usize {
        self.state.calls.lock().expect("calls lock").len()
    }

    fn call_paths(&self) -> Vec<Vec<u8>> {
        self.state.calls.lock().expect("calls lock").clone()
    }

    fn wait_calls(&self, expected: usize, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut calls = self.state.calls.lock().expect("calls lock");
        while calls.len() < expected {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self
                .state
                .ready
                .wait_timeout(calls, left)
                .expect("calls wait");
            calls = guard;
            if result.timed_out() && calls.len() < expected {
                return false;
            }
        }
        true
    }
}

fn apply(outcome: Outcome) -> Result<RootPresence, RootProbeError> {
    match outcome {
        Outcome::Absent => Ok(RootPresence::Absent),
        Outcome::Present => Ok(RootPresence::PresentUnverified),
        Outcome::Error(message) => Err(RootProbeError::new(message)),
        Outcome::Panic => panic!("scripted probe panic"),
    }
}

impl RootProbe for ScriptedProbe {
    fn probe(&self, root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        use std::os::unix::ffi::OsStrExt;
        self.state
            .calls
            .lock()
            .expect("calls lock")
            .push(root.as_os_str().as_bytes().to_vec());
        self.state.ready.notify_all();
        let scripted = self.state.script.lock().expect("script lock").pop_front();
        let Some(scripted) = scripted else {
            return Err(RootProbeError::new("unexpected probe call"));
        };
        match scripted {
            ScriptedCall::Immediate(outcome) => apply(outcome),
            ScriptedCall::Blocked { gate, outcome } => {
                gate.enter_and_wait();
                apply(outcome)
            }
        }
    }
}

fn probe_arc(probe: &Arc<ScriptedProbe>) -> Arc<dyn RootProbe + Send + Sync> {
    probe.clone()
}

fn open_panel(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:check-data-locations")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    Ok(())
}
