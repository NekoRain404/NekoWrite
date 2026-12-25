//! NKO-118/129 read-only three-target migration preflight on the real
//! Headless `app_root`: ordered marker probe, frozen summary text and fresh
//! Retry results.

#![cfg(target_os = "linux")]

use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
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
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

struct FixedEnglish;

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

const NEW_ID: &str = "nekooffice";
const LEGACY_ID: &str = "dev.nekowite.app";
const MARKER_ID: &str = "nekooffice.migration";
const SUMMARY: &str = "id:data-location-summary";

const CHECKING: &str = "Checking data locations…";
const INDETERMINATE: &str = "Cannot determine migration status. Nothing was changed.";
const MARKER_PRESENT: &str = "A migration may be unfinished. Reconcile before proceeding.";
const BOTH_EXIST: &str = "Both locations exist. Verify them before any migration.";
const NEW_ONLY: &str = "The proposed location exists and still needs verification.";
const LEGACY_ONLY: &str = "Review migration from the legacy location to the proposed location. Nothing will be copied now.";
const ALL_ABSENT: &str = "None of the checked entries were found. Other data may still exist.";

#[derive(Clone, Copy, Debug)]
enum Reply {
    Absent,
    Present,
    Error(&'static str),
    Panic,
}

impl Reply {
    fn label(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Present => "present-unverified",
            Self::Error(_) | Self::Panic => "failed",
        }
    }
}

struct Gate {
    state: Mutex<(bool, bool)>,
    ready: Condvar,
}

impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((false, false)),
            ready: Condvar::new(),
        })
    }

    fn enter_and_wait(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.0 = true;
        self.ready.notify_all();
        while !state.1 {
            state = self.ready.wait(state).expect("gate wait");
        }
    }

    fn wait_entered(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().expect("gate lock");
        while !state.0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self.ready.wait_timeout(state, left).expect("gate wait");
            state = guard;
            if result.timed_out() && !state.0 {
                return false;
            }
        }
        true
    }

    fn release(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.1 = true;
        self.ready.notify_all();
    }
}

// A failed assertion must unpark the blocking worker before `app` drops; this
// guard is declared after `app`, so its Drop runs first. release is idempotent.
struct GateRelease<'a>(&'a Gate);
impl Drop for GateRelease<'_> {
    fn drop(&mut self) {
        self.0.release();
    }
}

struct Call {
    gate: Option<Arc<Gate>>,
    reply: Reply,
}

impl Call {
    fn immediate(reply: Reply) -> Self {
        Self { gate: None, reply }
    }

    fn blocked(gate: &Arc<Gate>, reply: Reply) -> Self {
        Self {
            gate: Some(Arc::clone(gate)),
            reply,
        }
    }
}

fn script(groups: &[[Reply; 3]]) -> Vec<Call> {
    groups
        .iter()
        .flat_map(|group| group.iter().map(|reply| Call::immediate(*reply)))
        .collect()
}

struct Probe {
    script: Mutex<VecDeque<Call>>,
    calls: Mutex<Vec<Vec<u8>>>,
}

impl Probe {
    fn new(script: Vec<Call>) -> Self {
        Self {
            script: Mutex::new(script.into()),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn calls(&self) -> Vec<Vec<u8>> {
        self.calls.lock().expect("calls lock").clone()
    }
}

impl RootProbe for Probe {
    fn probe(&self, root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        self.calls
            .lock()
            .expect("calls lock")
            .push(root.as_os_str().as_bytes().to_vec());
        let call = self
            .script
            .lock()
            .expect("script lock")
            .pop_front()
            .expect("scripted probe reply");
        if let Some(gate) = &call.gate {
            gate.enter_and_wait();
        }
        match call.reply {
            Reply::Absent => Ok(RootPresence::Absent),
            Reply::Present => Ok(RootPresence::PresentUnverified),
            Reply::Error(message) => Err(RootProbeError::new(message)),
            Reply::Panic => panic!("scripted probe panic"),
        }
    }
}

fn probe_arc(probe: &Arc<Probe>) -> Arc<dyn RootProbe + Send + Sync> {
    probe.clone()
}

fn plan_for(base: &str) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from(base)),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    plan
}

fn expected_paths(base: &str) -> Vec<Vec<u8>> {
    [NEW_ID, LEGACY_ID, MARKER_ID]
        .map(|leaf| format!("{base}/{leaf}").into_bytes())
        .to_vec()
}

fn start_headless(plan: StartupPlan, probe: &Arc<Probe>) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(
            AppProps::new(plan, probe_arc(probe)).with_system_locale_port(Arc::new(FixedEnglish)),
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

fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    app.wait_until(
        &format!("{selector} == {expected:?}"),
        Duration::from_secs(5),
        |screen| {
            screen
                .accessibility(Some(selector))
                .ok()
                .flatten()
                .is_some_and(|node| node.name == expected)
        },
    )?;
    let actual = view_text(app, selector);
    if actual != expected {
        return Err(format!(
            "{selector} showed {actual:?}, expected {expected:?}"
        ));
    }
    Ok(())
}

fn wait_status(app: &mut Headless, id: &str, expected: &str) -> Result<(), String> {
    wait_text(app, &format!("id:data-location-status-{id}"), expected)
}

fn wait_group(app: &mut Headless, labels: [&str; 3], summary: &str) -> Result<(), String> {
    wait_text(app, SUMMARY, summary)?;
    for (id, expected) in [NEW_ID, LEGACY_ID, MARKER_ID].into_iter().zip(labels) {
        wait_status(app, id, expected)?;
    }
    Ok(())
}

fn open_panel(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:check-data-locations")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    Ok(())
}

#[test]
fn presence_groups_show_frozen_summary_and_probe_three_targets_in_order() -> Result<(), String> {
    let cases: [([Reply; 3], &str); 5] = [
        ([Reply::Absent, Reply::Absent, Reply::Absent], ALL_ABSENT),
        ([Reply::Absent, Reply::Present, Reply::Absent], LEGACY_ONLY),
        ([Reply::Present, Reply::Absent, Reply::Absent], NEW_ONLY),
        ([Reply::Present, Reply::Present, Reply::Absent], BOTH_EXIST),
        (
            [Reply::Absent, Reply::Absent, Reply::Present],
            MARKER_PRESENT,
        ),
    ];
    for (index, (group, expected_summary)) in cases.into_iter().enumerate() {
        let base = format!("/tmp/nko118-preflight-case-{index}");
        let probe = Arc::new(Probe::new(script(&[group])));
        let mut app = start_headless(plan_for(&base), &probe)?;
        open_panel(&mut app)?;
        wait_group(&mut app, group.map(Reply::label), expected_summary)?;
        assert_eq!(
            view_text(&app, &format!("id:data-location-path-{NEW_ID}")),
            format!("{base}/nekooffice")
        );
        assert_eq!(
            view_text(&app, &format!("id:data-location-path-{LEGACY_ID}")),
            format!("{base}/dev.nekowite.app")
        );
        assert_eq!(
            view_text(&app, &format!("id:data-location-path-{MARKER_ID}")),
            format!("{base}/nekooffice.migration")
        );
        assert_eq!(
            probe.calls(),
            expected_paths(&base),
            "case {index} probes new, legacy then marker once each"
        );
    }
    Ok(())
}

#[test]
fn failed_outcome_overrides_marker_summary_for_each_role() -> Result<(), String> {
    for failed in 0..3 {
        let base = format!("/tmp/nko118-preflight-failed-{failed}");
        let mut group = [Reply::Present, Reply::Present, Reply::Present];
        group[failed] = Reply::Error("Permission denied");
        let probe = Arc::new(Probe::new(script(&[group])));
        let mut app = start_headless(plan_for(&base), &probe)?;
        open_panel(&mut app)?;
        wait_group(&mut app, group.map(Reply::label), INDETERMINATE)?;
        assert_eq!(
            probe.calls(),
            expected_paths(&base),
            "failed role {failed} must not short-circuit the other probes"
        );
    }
    Ok(())
}

#[test]
fn configuration_failure_keeps_indeterminate_summary_without_probing() -> Result<(), String> {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: None,
        home: None,
    });
    assert!(plan.configuration_failure.is_some());
    let probe = Arc::new(Probe::new(Vec::new()));
    let mut app = start_headless(plan, &probe)?;
    open_panel(&mut app)?;
    wait_text(&mut app, SUMMARY, INDETERMINATE)?;
    assert_eq!(view_text(&app, "id:data-location-status-config"), "failed");
    assert!(probe.calls().is_empty());
    app.press("id:data-location-retry")?;
    wait_text(&mut app, SUMMARY, INDETERMINATE)?;
    app.settle();
    assert!(
        probe.calls().is_empty(),
        "configuration failure never starts a probe worker"
    );
    Ok(())
}

#[test]
fn worker_failure_keeps_indeterminate_summary_and_marks_every_row_failed() -> Result<(), String> {
    let base = "/tmp/nko118-preflight-panic";
    let probe = Arc::new(Probe::new(vec![Call::immediate(Reply::Panic)]));
    let mut app = start_headless(plan_for(base), &probe)?;
    open_panel(&mut app)?;
    wait_text(&mut app, SUMMARY, INDETERMINATE)?;
    for id in [NEW_ID, LEGACY_ID, MARKER_ID] {
        wait_status(&mut app, id, "failed")?;
    }
    assert_eq!(
        probe.calls(),
        vec![format!("{base}/nekooffice").into_bytes()],
        "panic stops the worker at the first probe"
    );
    Ok(())
}

#[test]
fn unfinished_check_shows_checking_summary_until_all_outcomes_arrive() -> Result<(), String> {
    let base = "/tmp/nko118-preflight-checking";
    let second = Gate::new();
    let third = Gate::new();
    let probe = Arc::new(Probe::new(vec![
        Call::immediate(Reply::Absent),
        Call::blocked(&second, Reply::Present),
        Call::blocked(&third, Reply::Absent),
    ]));
    let mut app = start_headless(plan_for(base), &probe)?;
    let _second_release = GateRelease(&second);
    let _third_release = GateRelease(&third);
    open_panel(&mut app)?;
    assert!(
        second.wait_entered(Duration::from_secs(5)),
        "second target parked in gate"
    );
    assert_eq!(probe.calls().len(), 2, "first target completed");
    wait_text(&mut app, SUMMARY, CHECKING)?;
    for id in [NEW_ID, LEGACY_ID, MARKER_ID] {
        wait_status(&mut app, id, "checking")?;
    }
    second.release();
    assert!(
        third.wait_entered(Duration::from_secs(5)),
        "third target parked in gate"
    );
    assert_eq!(
        probe.calls().len(),
        3,
        "first two targets did not advance UI"
    );
    wait_text(&mut app, SUMMARY, CHECKING)?;
    for id in [NEW_ID, LEGACY_ID, MARKER_ID] {
        wait_status(&mut app, id, "checking")?;
    }
    third.release();
    wait_group(
        &mut app,
        ["absent", "present-unverified", "absent"],
        LEGACY_ONLY,
    )?;
    assert_eq!(probe.calls(), expected_paths(base));
    Ok(())
}

#[test]
fn retry_after_completion_displays_fresh_three_target_group() -> Result<(), String> {
    let base = "/tmp/nko118-preflight-retry";
    let first = [Reply::Present, Reply::Absent, Reply::Absent];
    let second = [Reply::Absent, Reply::Present, Reply::Present];
    let probe = Arc::new(Probe::new(script(&[first, second])));
    let mut app = start_headless(plan_for(base), &probe)?;
    open_panel(&mut app)?;
    wait_group(&mut app, first.map(Reply::label), NEW_ONLY)?;
    assert_eq!(probe.calls(), expected_paths(base));
    assert_eq!(probe.calls().len(), 3);

    app.press("id:data-location-retry")?;
    wait_group(&mut app, second.map(Reply::label), MARKER_PRESENT)?;
    let grouped = [expected_paths(base), expected_paths(base)].concat();
    assert_eq!(
        probe.calls(),
        grouped,
        "Retry probes new, legacy, marker in that order again"
    );
    assert_eq!(probe.calls().len(), 6);
    Ok(())
}

#[test]
fn close_cancel_and_home_templates_navigation_remain_available() -> Result<(), String> {
    let base = "/tmp/nko118-preflight-close";
    let group = [Reply::Absent, Reply::Absent, Reply::Absent];
    let probe = Arc::new(Probe::new(script(&[group, group])));
    let mut app = start_headless(plan_for(base), &probe)?;
    open_panel(&mut app)?;
    wait_group(&mut app, ["absent", "absent", "absent"], ALL_ABSENT)?;

    app.press("id:data-location-cancel")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);
    assert!(!app.screen().matches(SUMMARY)?);
    assert!(app.screen().matches("id:check-data-locations")?);

    open_panel(&mut app)?;
    wait_group(&mut app, ["absent", "absent", "absent"], ALL_ABSENT)?;
    assert_eq!(probe.calls().len(), 6, "fresh worker");
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);
    assert!(app.screen().matches("id:check-data-locations")?);

    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().matches("id:check-data-locations")?);
    Ok(())
}

#[test]
fn long_location_paths_keep_panel_controls_active_in_viewport() -> Result<(), String> {
    let long_base = format!(
        "/tmp/{}/{}/{}/{}",
        "nko118-segment-".repeat(6),
        "long-path-".repeat(8),
        "x".repeat(120),
        "y".repeat(120)
    );
    let absent = [Reply::Absent, Reply::Absent, Reply::Absent];
    let new_only = [Reply::Present, Reply::Absent, Reply::Absent];
    let mut scripted = script(&[absent, absent, absent]);
    scripted.extend(script(&[new_only]));
    let probe = Arc::new(Probe::new(scripted));
    let mut app = start_headless(plan_for(&long_base), &probe)?;
    open_panel(&mut app)?;
    wait_group(&mut app, ["absent", "absent", "absent"], ALL_ABSENT)?;

    for button in [
        "data-location-retry",
        "data-location-close",
        "data-location-cancel",
    ] {
        let selector = format!("id:{button}");
        let layout = app
            .screen()
            .layout(&selector)?
            .unwrap_or_else(|| panic!("{selector} has no layout bounds"));
        assert!(!layout.hidden, "{selector} is hidden");
        assert!(!layout.clipped, "{selector} is clipped");
        let bounds = layout.bounds;
        assert!(
            bounds.size.width.0 > 0.0 && bounds.size.height.0 > 0.0,
            "{selector} has empty bounds: {bounds:?}"
        );
        assert!(
            bounds.origin.x.0 >= 0.0 && bounds.origin.y.0 >= 0.0,
            "{selector} starts outside the viewport: {bounds:?}"
        );
        assert!(
            bounds.origin.x.0 + bounds.size.width.0 <= 960.0
                && bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
            "{selector} extends past the viewport: {bounds:?}"
        );
    }

    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_group(&mut app, ["absent", "absent", "absent"], ALL_ABSENT)?;
    app.press("id:data-location-cancel")?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_group(&mut app, ["absent", "absent", "absent"], ALL_ABSENT)?;
    assert_eq!(probe.calls().len(), 9);
    app.press("id:data-location-retry")?;
    wait_group(&mut app, new_only.map(Reply::label), NEW_ONLY)?;
    assert_eq!(probe.calls().len(), 12);
    let expected: Vec<Vec<u8>> = (0..4).flat_map(|_| expected_paths(&long_base)).collect();
    assert_eq!(
        probe.calls(),
        expected,
        "each open and Retry repeats the ordered three-target probe"
    );
    Ok(())
}
