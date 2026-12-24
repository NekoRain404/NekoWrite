//! Locale runtime behavior without a settings root: initial failure retention,
//! system-only refresh and coalesced re-reads.

#![cfg(target_os = "linux")]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[derive(Clone)]
struct Gate {
    state: Arc<(Mutex<(bool, bool)>, Condvar)>,
}

impl Gate {
    fn new() -> Self {
        Self {
            state: Arc::new((Mutex::new((false, false)), Condvar::new())),
        }
    }

    fn enter_and_wait(&self) {
        let (lock, cv) = &*self.state;
        let mut state = lock.lock().expect("gate");
        state.0 = true;
        cv.notify_all();
        while !state.1 {
            state = cv.wait(state).expect("gate wait");
        }
    }

    fn wait_entered(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let (lock, cv) = &*self.state;
        let mut state = lock.lock().expect("gate");
        while !state.0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (next, _) = cv.wait_timeout(state, left).expect("gate wait");
            state = next;
        }
        true
    }

    fn release(&self) {
        let (lock, cv) = &*self.state;
        let mut state = lock.lock().expect("gate");
        state.1 = true;
        cv.notify_all();
    }
}

#[derive(Clone)]
struct Step {
    reply: SystemLocaleRead,
    gate: Option<Gate>,
}

#[derive(Clone)]
struct ScriptedPort {
    reads: Arc<Mutex<VecDeque<Step>>>,
    calls: Arc<AtomicUsize>,
}

impl ScriptedPort {
    fn new(steps: Vec<Step>) -> Self {
        Self {
            reads: Arc::new(Mutex::new(steps.into())),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl SystemLocalePort for ScriptedPort {
    fn read(
        &self,
        _cancel: &nekooffice_platform::settings::SettingsCancelFlag,
    ) -> SystemLocaleRead {
        let step = self.reads.lock().expect("reads").pop_front();
        self.calls.fetch_add(1, Ordering::SeqCst);
        match step {
            Some(Step { reply, gate }) => {
                if let Some(gate) = gate {
                    gate.enter_and_wait();
                }
                reply
            }
            None => SystemLocaleRead::Unavailable,
        }
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

fn start(port: ScriptedPort) -> Result<Headless, String> {
    let props = AppProps::new(
        StartupPlan::empty(),
        Arc::new(AbsentProbe) as Arc<dyn RootProbe + Send + Sync>,
    )
    .with_system_locale_port(Arc::new(port));
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props))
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

fn wait_text_contains(app: &mut Headless, selector: &str, needle: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, selector).contains(needle) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} to contain {needle:?}; got {:?}",
                view_text(app, selector)
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn step(reply: SystemLocaleRead) -> Step {
    Step { reply, gate: None }
}

fn candidates(tag: &str) -> SystemLocaleRead {
    SystemLocaleRead::Candidates(vec![
        nekooffice_localization::LanguageTag::parse(tag).expect("tag"),
    ])
}

#[test]
fn initial_read_failure_keeps_english_bootstrap() -> Result<(), String> {
    for reply in [SystemLocaleRead::Unavailable, SystemLocaleRead::Cancelled] {
        let mut app = start(ScriptedPort::new(vec![step(reply)]))?;
        app.wait_for("id:page-home")?;
        assert_eq!(view_text(&app, "id:settings-open"), "Settings…");
        app.press("id:settings-open")?;
        app.wait_for("id:settings-panel")?;
        assert_eq!(view_text(&app, "id:settings-title"), "Settings");
    }
    Ok(())
}

#[test]
fn system_unknown_tag_keeps_english_and_system_selection() -> Result<(), String> {
    let mut app = start(ScriptedPort::new(vec![step(candidates("fr"))]))?;
    app.wait_for("id:page-home")?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    assert_eq!(view_text(&app, "id:settings-title"), "Settings");
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-system"))?
            .expect("system radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    Ok(())
}

#[test]
fn refresh_coalesces_to_one_latest_read_and_updates_system_language() -> Result<(), String> {
    let gate = Gate::new();
    let port = ScriptedPort::new(vec![
        step(candidates("en")),
        Step {
            reply: candidates("zh-CN"),
            gate: Some(gate.clone()),
        },
        step(candidates("ja")),
    ]);
    let calls = Arc::clone(&port.calls);
    let mut app = start(port)?;
    app.wait_for("id:page-home")?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-refresh")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-language-refresh")?;
    // Give the reactive loop a chance to record the single reread bit.
    app.wait(Duration::from_millis(40))?;
    gate.release();
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-system"))?
            .expect("system radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    Ok(())
}

#[test]
fn no_preference_and_manual_refresh_button_are_visible_when_system_selected() -> Result<(), String>
{
    let mut app = start(ScriptedPort::new(vec![step(
        SystemLocaleRead::NoPreference,
    )]))?;
    app.wait_for("id:page-home")?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    assert_eq!(view_text(&app, "id:settings-title"), "Settings");
    assert!(app.screen().matches("id:settings-language-refresh")?);
    assert!(
        view_text(&app, "id:settings-language-refresh-hint").contains("returning to this window")
    );
    Ok(())
}

#[test]
fn snapshot_equality_covers_preference_and_diagnostics() {
    use nekooffice_app::snapshot::LocaleSnapshot;
    use nekooffice_localization::builtin::builtin_catalogs;
    use nekooffice_localization::{LanguageTag, LocalePreference};

    let boot = LocaleSnapshot::bootstrap();
    assert_eq!(boot.generation().get(), 0);
    let en = LanguageTag::parse("en").unwrap();
    let resolved = boot.resolved_catalog();
    let explicit_en = boot
        .advance(LocalePreference::Explicit(en.clone()), resolved.clone())
        .expect("preference-only change must publish");
    assert_eq!(explicit_en.generation().get(), 1);
    assert_eq!(
        explicit_en.preference(),
        &LocalePreference::Explicit(en.clone())
    );
    assert_eq!(
        explicit_en.advance(LocalePreference::Explicit(en), resolved),
        None
    );

    let catalogs = builtin_catalogs().unwrap();
    let ja = catalogs
        .resolve_system_candidates(&[LanguageTag::parse("ja").unwrap()])
        .unwrap();
    let explicit_ja = explicit_en
        .advance(
            LocalePreference::Explicit(LanguageTag::parse("ja").unwrap()),
            ja,
        )
        .unwrap();
    assert_eq!(explicit_ja.generation().get(), 2);

    let unsupported = catalogs
        .resolve_system_candidates(&[LanguageTag::parse("fr").unwrap()])
        .unwrap();
    let unknown = explicit_ja
        .advance(
            LocalePreference::Explicit(LanguageTag::parse("fr").unwrap()),
            unsupported,
        )
        .unwrap();
    assert!(!unknown.diagnostics().is_empty());
    assert_eq!(unknown.generation().get(), 3);
}

#[test]
fn foreground_lifecycle_transition_triggers_system_locale_reread() -> Result<(), String> {
    let port = ScriptedPort::new(vec![step(candidates("en")), step(candidates("ja"))]);
    let calls = Arc::clone(&port.calls);
    let mut app = start(port)?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:settings-open"), "Settings…");
    app.set_environment("lifecycle.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("lifecycle.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    wait_text_contains(&mut app, "id:settings-open", "設定…")?;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    Ok(())
}
