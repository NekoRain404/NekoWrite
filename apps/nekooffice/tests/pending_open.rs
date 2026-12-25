//! NKO-129 CLI cold-start pending-open intents: real headless Home surface
//! and pure-behavior test module (respectively in `pure`).

#![cfg(target_os = "linux")]

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_app::startup_migration::pending_open::{
    MAX_DISPLAY_PATH_CHARS, MAX_REJECTION_HINTS, PendingOpenSnapshot, parse_invocation,
};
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

#[path = "pending_open/pure.rs"]
mod pure;

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

fn valid_plan() -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from("/tmp/nko129-pending-xdg")),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    plan
}

fn parse(values: &[&str], cwd: Option<&str>) -> PendingOpenSnapshot {
    let owned: Vec<OsString> = values.iter().map(OsString::from).collect();
    parse_invocation(&owned, cwd.map(Path::new))
}

fn parse_os(values: &[OsString], cwd: Option<&str>) -> PendingOpenSnapshot {
    parse_invocation(values, cwd.map(Path::new))
}

fn path_bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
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

fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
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

fn wait_text_contains(app: &mut Headless, selector: &str, needle: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector).contains(needle),
        &format!("{selector} to contain {needle:?}"),
    )
}

fn wait_text_equals(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected:?}"),
    )
}

fn pending_props(plan: StartupPlan, snapshot: PendingOpenSnapshot) -> AppProps {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    AppProps::with_pending_open(plan, probe, snapshot)
}

#[test]
fn headless_no_args_home_is_unchanged() -> Result<(), String> {
    let plan = valid_plan();
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let mut app = start_headless(AppProps::new(plan, probe))?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:page-title"), "Home");
    assert!(present(&app, "id:check-data-locations")?);
    assert!(!present(&app, "id:pending-open-panel")?);
    assert!(!present(&app, "id:pending-open-cancel-first")?);
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!present(&app, "id:pending-open-panel")?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:pending-open-panel")?);
    assert!(present(&app, "id:check-data-locations")?);
    Ok(())
}

#[test]
fn headless_home_shows_pending_metadata_and_cancels_first_fifo_item() -> Result<(), String> {
    let long_first = format!("/{}/草稿.md", "very-long-directory-segment-".repeat(8));
    let snapshot = parse(&[long_first.as_str(), "/tmp/two.md"], None);
    let mut app = start_headless(pending_props(valid_plan(), snapshot))?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    wait_text_contains(&mut app, "id:pending-open-count", "2")?;
    wait_text_contains(&mut app, "id:pending-open-first-id", "1")?;
    wait_text_contains(&mut app, "id:pending-open-first-path", "草稿.md")?;
    let first_path = view_text(&app, "id:pending-open-first-path");
    assert!(
        first_path.chars().count() <= MAX_DISPLAY_PATH_CHARS,
        "bounded path: {first_path}"
    );
    assert!(first_path.starts_with('…'), "{first_path}");
    let not_opened = view_text(&app, "id:pending-open-not-opened");
    assert!(
        not_opened.to_lowercase().contains("not opened"),
        "{not_opened}"
    );
    let root_unverified = view_text(&app, "id:pending-open-root-unverified");
    assert!(
        root_unverified.to_lowercase().contains("not verified"),
        "{root_unverified}"
    );
    let not_kept = view_text(&app, "id:pending-open-not-kept");
    assert!(not_kept.to_lowercase().contains("not kept"), "{not_kept}");

    let layout = app
        .screen()
        .layout("id:pending-open-cancel-first")?
        .ok_or("missing cancel-first layout")?;
    assert!(
        !layout.hidden && !layout.clipped,
        "cancel must be reachable"
    );
    let bounds = layout.bounds;
    assert!(
        bounds.origin.x.0 >= 0.0 && bounds.origin.y.0 >= 0.0,
        "{bounds:?}"
    );
    assert!(
        bounds.origin.x.0 + bounds.size.width.0 <= 960.0,
        "cancel stays inside 960 width: {bounds:?}"
    );
    assert!(
        bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
        "cancel stays inside 640 height: {bounds:?}"
    );

    app.press("id:pending-open-cancel-first")?;
    wait_text_contains(&mut app, "id:pending-open-count", "1")?;
    wait_text_contains(&mut app, "id:pending-open-first-id", "2")?;
    wait_text_contains(&mut app, "id:pending-open-first-path", "/tmp/two.md")?;

    app.press("id:pending-open-cancel-first")?;
    wait_until(
        &mut app,
        |app| {
            !app.screen()
                .matches("id:pending-open-panel")
                .expect("valid selector")
        },
        "pending panel to disappear after last cancel",
    )?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:pending-open-cancel-first")?);
    Ok(())
}

#[test]
fn headless_error_batch_shows_bounded_rejections_and_zero_pending() -> Result<(), String> {
    let snapshot = parse(
        &["/tmp/valid.md", "--new-window", "-x", "file:///a", "", "-z"],
        None,
    );
    assert_eq!(snapshot.rejected_total(), 5);
    assert!(snapshot.intents().is_empty());
    let mut app = start_headless(pending_props(valid_plan(), snapshot))?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    wait_text_contains(&mut app, "id:pending-open-count", "0")?;
    wait_text_contains(&mut app, "id:pending-open-rejected-count", "5")?;
    let count_text = view_text(&app, "id:pending-open-rejected-count");
    assert!(count_text.contains("nothing was queued"), "{count_text}");
    assert_eq!(
        app.screen().count("id:pending-open-rejection")?,
        MAX_REJECTION_HINTS,
        "displayed rejection hints are bounded"
    );
    assert!(
        !present(&app, "id:pending-open-cancel-first")?,
        "nothing queued means nothing to cancel"
    );
    for text in app.screen().texts() {
        assert!(
            !text.contains("/tmp/valid.md"),
            "rejected batch path is not shown: {text}"
        );
    }
    Ok(())
}

#[test]
fn headless_pending_survives_navigation_and_location_panel_actions() -> Result<(), String> {
    let snapshot = parse(&["/tmp/one.md", "/tmp/two.md"], None);
    let mut app = start_headless(pending_props(valid_plan(), snapshot))?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    wait_text_contains(&mut app, "id:pending-open-count", "2")?;
    wait_text_contains(&mut app, "id:pending-open-first-id", "1")?;
    wait_text_contains(&mut app, "id:pending-open-first-path", "/tmp/one.md")?;

    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!present(&app, "id:pending-open-panel")?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    wait_text_contains(&mut app, "id:pending-open-count", "2")?;
    wait_text_contains(&mut app, "id:pending-open-first-id", "1")?;

    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!present(&app, "id:pending-open-panel")?);
    // Wait for the initial read-only result before Retry so the test never
    // lands on the legitimate "previous check still finishing" busy branch.
    wait_text_equals(&mut app, "id:data-location-status-nekooffice", "absent")?;
    app.press("id:data-location-retry")?;
    wait_text_equals(&mut app, "id:data-location-status-nekooffice", "absent")?;
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    wait_text_contains(&mut app, "id:pending-open-count", "2")?;
    wait_text_contains(&mut app, "id:pending-open-first-id", "1")?;
    wait_text_contains(&mut app, "id:pending-open-first-path", "/tmp/one.md")?;

    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.press("id:data-location-cancel")?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    wait_text_contains(&mut app, "id:pending-open-count", "2")?;
    wait_text_contains(&mut app, "id:pending-open-first-id", "1")?;
    Ok(())
}
