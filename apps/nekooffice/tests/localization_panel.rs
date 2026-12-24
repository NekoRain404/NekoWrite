//! Settings language selector and locale persistence through the existing
//! single-writer settings queue, using the shared fake settings harness.

#![cfg(target_os = "linux")]
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::LinuxVerifiedRootPort;
use nekooffice_platform::settings::{SettingsDocument, SettingsFileRefusal};
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "settings_persist/fake.rs"]
mod fake;
#[path = "settings_persist/support.rs"]
mod support;
use fake::{FakeSettingsPort, Gate, ReadReply, ReadStep, WriteReply, WriteStep};
use support::*;

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn wait_text_contains(app: &mut Headless, selector: &str, needle: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, selector).contains(needle) {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} to contain {needle:?}; got {:?}",
                view_text(app, selector)
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

#[derive(Clone)]
struct Step {
    reply: SystemLocaleRead,
    gate: Option<Gate>,
}

#[derive(Clone)]
struct ScriptedLocalePort {
    reads: Arc<Mutex<VecDeque<Step>>>,
    calls: Arc<AtomicUsize>,
}

impl ScriptedLocalePort {
    fn new(steps: Vec<Step>) -> Self {
        Self {
            reads: Arc::new(Mutex::new(steps.into())),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl SystemLocalePort for ScriptedLocalePort {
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

fn start_headless(props: AppProps) -> Result<Headless, String> {
    start_headless_sized(props, 960.0, 640.0)
}

fn start_headless_sized(props: AppProps, width: f32, height: f32) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(height)),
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

fn start_locale_app(
    tag: &str,
    port: ScriptedLocalePort,
    reads: Vec<ReadStep>,
    writes: Vec<WriteStep>,
) -> Result<(Headless, FakeSettingsPort, fake::FakeLease), String> {
    let base = fresh_base(tag);
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let fake = FakeSettingsPort::new(reads, writes);
    let lease = fake.install(seed + 1);
    let props = AppProps::new(plan_for_base(&base_string(&base)), Arc::new(FsProbe))
        .with_verified_root_port(Arc::new(LinuxVerifiedRootPort::new()))
        .with_verified_root_seeds(0, seed)
        .with_system_locale_port(Arc::new(port));
    let mut app = start_headless(props)?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    Ok((app, fake, lease))
}

fn candidate(tag: &str) -> SystemLocaleRead {
    SystemLocaleRead::Candidates(vec![
        nekooffice_localization::LanguageTag::parse(tag).expect("tag"),
    ])
}

fn step(tag: &str) -> Step {
    Step {
        reply: candidate(tag),
        gate: None,
    }
}

fn saved_write(seed: u64) -> WriteStep {
    WriteStep::immediate(WriteReply::Replaced(fake::baseline(seed)))
}

fn absent_read() -> ReadStep {
    ReadStep::immediate(ReadReply::Absent)
}

#[test]
fn system_initial_locale_translates_panel_and_manual_choice_persists() -> Result<(), String> {
    let port = ScriptedLocalePort::new(vec![step("zh-CN")]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-initial-select",
        port,
        vec![absent_read()],
        vec![saved_write(2)],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "设置")?;
    let group = app
        .screen()
        .accessibility(Some("id:settings-language"))?
        .expect("language group");
    assert_eq!(group.name, "语言");
    assert_eq!(view_text(&app, "id:settings-language-system"), "跟随系统");
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-system"))?
            .expect("system radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert!(view_text(&app, "id:settings-language-refresh-hint").contains("返回此窗口"));
    app.press("id:settings-language-ja")?;
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    let written = SettingsDocument::decode(fake.writes()[0].request.bytes.as_bytes())
        .expect("written settings");
    assert_eq!(
        written.locale(),
        nekooffice_localization::LocalePreference::Explicit(
            nekooffice_localization::LanguageTag::parse("ja").unwrap()
        )
    );
    wait_text_contains(&mut app, "id:settings-language-save-status", "保存")?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-ja"))?
            .expect("ja radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    app.press("id:settings-close")?;
    app.wait_for_gone("id:settings-panel", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:settings-open"), "設定…");
    Ok(())
}

#[test]
fn manual_choice_survives_late_system_result() -> Result<(), String> {
    let gate = Gate::new();
    let port = ScriptedLocalePort::new(vec![
        step("en"),
        Step {
            reply: candidate("zh-CN"),
            gate: Some(gate.clone()),
        },
    ]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-late-system",
        port,
        vec![absent_read()],
        vec![saved_write(2)],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-refresh")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-language-ja")?;
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    gate.release();
    app.wait(Duration::from_millis(100))?;
    assert_eq!(view_text(&app, "id:settings-title"), "設定");
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-ja"))?
            .expect("ja radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    Ok(())
}

#[test]
fn refreshed_system_locale_applies_while_system_remains_selected() -> Result<(), String> {
    let port = ScriptedLocalePort::new(vec![step("en"), step("ja")]);
    let (mut app, _fake, _lease) = start_locale_app(
        "locale-refresh-system",
        port,
        vec![absent_read()],
        Vec::new(),
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-refresh")?;
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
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
fn locale_save_failure_is_session_only_and_retry_saves_latest() -> Result<(), String> {
    let port = ScriptedLocalePort::new(vec![step("en")]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-failed-retry",
        port,
        vec![absent_read()],
        vec![
            WriteStep::immediate(WriteReply::Refused(SettingsFileRefusal::Unavailable)),
            saved_write(3),
        ],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-es")?;
    wait_text_contains(&mut app, "id:settings-title", "Configuración")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "failed")?;
    assert!(app.screen().matches("id:settings-language-retry")?);
    assert!(view_text(&app, "id:settings-language-save-status").contains("esta sesión"));
    app.press("id:settings-language-retry")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "saved")?;
    assert!(fake.wait_writes(2, Duration::from_secs(5)));
    assert_eq!(view_text(&app, "id:settings-title"), "Configuración");
    Ok(())
}

#[test]
fn persisted_unknown_explicit_locale_has_its_own_radio() -> Result<(), String> {
    let bytes = SettingsDocument::default()
        .with_locale_tag("fr")
        .expect("tag")
        .encode()
        .unwrap()
        .into_bytes();
    let port = ScriptedLocalePort::new(vec![step("en")]);
    let (mut app, _fake, _lease) = start_locale_app(
        "locale-unknown-explicit",
        port,
        vec![ReadStep::immediate(ReadReply::Present {
            bytes,
            baseline: fake::baseline(1),
        })],
        Vec::new(),
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    let other = app
        .screen()
        .accessibility(Some("id:settings-language-other"))?
        .expect("unknown radio");
    assert_eq!(other.name, "Other: fr (English fallback)");
    assert_eq!(other.checked, Some(nsh_core::Checked::True));
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-system"))?
            .expect("system radio")
            .checked,
        Some(nsh_core::Checked::False)
    );
    Ok(())
}

#[test]
fn system_unknown_candidate_does_not_become_explicit_selection() -> Result<(), String> {
    let port = ScriptedLocalePort::new(vec![step("fr")]);
    let (mut app, _fake, _lease) = start_locale_app(
        "locale-system-unknown",
        port,
        vec![absent_read()],
        Vec::new(),
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-system"))?
            .expect("system radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert!(!app.screen().matches("id:settings-language-other")?);
    Ok(())
}

#[test]
fn narrow_spanish_language_group_keeps_accessible_names_unclipped() -> Result<(), String> {
    let port = ScriptedLocalePort::new(vec![step("es")]);
    let calls = Arc::clone(&port.calls);
    let base = fresh_base("locale-narrow-spanish");
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let fake = FakeSettingsPort::new(vec![absent_read()], Vec::new());
    let lease = fake.install(seed + 1);
    let props = AppProps::new(plan_for_base(&base_string(&base)), Arc::new(FsProbe))
        .with_verified_root_port(Arc::new(LinuxVerifiedRootPort::new()))
        .with_verified_root_seeds(0, seed)
        .with_system_locale_port(Arc::new(port));
    let mut app = start_headless_sized(props, 420.0, 900.0)?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_text_contains(&mut app, "id:settings-title", "Configuración")?;
    let group = app
        .screen()
        .accessibility(Some("id:settings-language"))?
        .expect("group");
    assert_eq!(group.name, "Idioma");
    for (selector, expected) in [
        ("id:settings-language-system", "Sistema"),
        ("id:settings-language-en", "English"),
        ("id:settings-language-es", "Español"),
    ] {
        let node = app.screen().accessibility(Some(selector))?.expect("option");
        assert_eq!(node.name, expected);
    }
    let layout = app
        .screen()
        .layout("id:settings-language")?
        .expect("layout");
    assert!(
        !layout.hidden && !layout.clipped,
        "language group clipped: {layout:?}"
    );
    let hint = app
        .screen()
        .layout("id:settings-language-refresh-hint")?
        .expect("hint layout");
    assert!(
        !hint.hidden && !hint.clipped,
        "refresh hint clipped: {hint:?}"
    );
    let hint_bounds = hint.bounds;
    assert!(
        hint_bounds.origin.x.0 >= 0.0
            && hint_bounds.origin.x.0 + hint_bounds.size.width.0 <= 420.0
            && hint_bounds.size.height.0 > 20.0,
        "refresh hint must wrap inside 420px: {hint_bounds:?}"
    );
    let refresh = app
        .screen()
        .layout("id:settings-language-refresh")?
        .expect("refresh layout");
    assert!(
        !refresh.hidden && !refresh.clipped,
        "refresh button clipped: {refresh:?}"
    );
    let refresh_bounds = refresh.bounds;
    assert!(
        refresh_bounds.origin.x.0 >= 0.0
            && refresh_bounds.origin.y.0 >= 0.0
            && refresh_bounds.origin.x.0 + refresh_bounds.size.width.0 <= 420.0
            && refresh_bounds.origin.y.0 + refresh_bounds.size.height.0 <= 900.0,
        "refresh button must stay inside 420px window: {refresh_bounds:?}"
    );
    let before = calls.load(Ordering::SeqCst);
    app.press("id:settings-language-refresh")?;
    assert_eq!(calls.load(Ordering::SeqCst), before + 1);
    drop(lease);
    Ok(())
}

#[test]
fn persisted_parent_mapped_tag_is_not_labelled_english_fallback() -> Result<(), String> {
    let bytes = SettingsDocument::default()
        .with_locale_tag("zh-Hant-HK")
        .expect("tag")
        .encode()
        .unwrap()
        .into_bytes();
    let port = ScriptedLocalePort::new(vec![step("en")]);
    let (mut app, _fake, _lease) = start_locale_app(
        "locale-explicit-parent",
        port,
        vec![ReadStep::immediate(ReadReply::Present {
            bytes,
            baseline: fake::baseline(1),
        })],
        Vec::new(),
    )?;
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
    let other = app
        .screen()
        .accessibility(Some("id:settings-language-other"))?
        .expect("mapped explicit radio");
    assert_eq!(other.name, "其他：zh-Hant-HK");
    assert_eq!(other.checked, Some(nsh_core::Checked::True));
    Ok(())
}

#[test]
fn language_group_keyboard_tab_arrow_and_focus_visible_are_observable() -> Result<(), String> {
    let port = ScriptedLocalePort::new(vec![step("zh-CN")]);
    let (mut app, _fake, _lease) = start_locale_app(
        "locale-keyboard",
        port,
        vec![absent_read()],
        vec![saved_write(2)],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "设置")?;
    let focused_background = |app: &Headless, selector: &str| -> Option<u32> {
        app.screen()
            .view_style(selector)
            .ok()
            .flatten()
            .and_then(|style| style.background_color)
    };
    let selected = 0xe7e5dfff;
    let mut entered = false;
    for _ in 0..20 {
        app.press_key("tab")?;
        if focused_background(&app, "id:settings-language-system") == Some(selected) {
            entered = true;
            break;
        }
    }
    assert!(
        entered,
        "Tab never reached the checked language radio with focus-visible styling"
    );
    app.press_key("right")?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-en"))?
            .expect("en radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert_eq!(
        focused_background(&app, "id:settings-language-en"),
        Some(selected)
    );
    assert_ne!(
        focused_background(&app, "id:settings-language-system"),
        Some(selected)
    );
    Ok(())
}
