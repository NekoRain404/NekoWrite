//! NKO-106/112/115 settings persistence app slice: Home entry, shared panel
//! slot, color-scheme application and root-linked single-writer lifecycle.

#![cfg(target_os = "linux")]

use std::sync::Arc;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_core::PasteEvent;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "settings_persist/fake.rs"]
mod fake;
#[path = "settings_persist/fake_flow.rs"]
mod fake_flow;
#[path = "settings_persist/fake_flow_recheck.rs"]
mod fake_flow_recheck;
#[path = "settings_persist/fake_recovery.rs"]
mod fake_recovery;
#[path = "settings_persist/real.rs"]
mod real;
#[path = "settings_persist/root_lease.rs"]
mod root_lease;
#[path = "settings_persist/support.rs"]
mod support;
use fake::{FakeLease, FakeSettingsPort, ReadStep, WriteStep};
use support::*;

fn authorized_fake_app(
    tag: &str,
    reads: Vec<ReadStep>,
    writes: Vec<WriteStep>,
) -> Result<(Headless, std::path::PathBuf, FakeSettingsPort, FakeLease), String> {
    let base = fresh_base(tag);
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let fake = FakeSettingsPort::new(reads, writes);
    let lease = fake.install(seed + 1);
    let mut app = start_root_app(&base, seed)?;
    authorize_existing_root(&mut app)?;
    Ok((app, base, fake, lease))
}

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

struct FixedEnglishLocale;

impl SystemLocalePort for FixedEnglishLocale {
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
    let props = props.with_system_locale_port(Arc::new(FixedEnglishLocale));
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

fn start_without_root() -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    start_headless(AppProps::new(StartupPlan::empty(), probe))
}

fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}

fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

fn go_home(app: &mut Headless) -> Result<(), String> {
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

fn new_note(app: &mut Headless, mdx: bool) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    if mdx {
        app.press("id:note-home-new-mdx")?;
    } else {
        app.press("id:note-home-new-md")?;
    }
    app.wait_for("id:note-editor")?;
    Ok(())
}

fn editor_text(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-editor")
        .expect("one editor input")
        .unwrap_or("")
        .to_owned()
}

fn memory_source(app: &Headless) -> String {
    view_text(app, "id:note-memory-source")
}

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

#[test]
fn settings_panel_without_root_is_read_only_and_matches_contract() -> Result<(), String> {
    let mut app = start_without_root()?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().matches("id:settings-open")?);
    assert_eq!(view_text(&app, "id:settings-open"), "Settings…");
    assert_visible_layout(&app, "id:check-data-locations")?;
    assert_visible_layout(&app, "id:settings-open")?;
    let check = app
        .screen()
        .layout("id:check-data-locations")?
        .expect("check layout");
    let settings = app
        .screen()
        .layout("id:settings-open")?
        .expect("settings layout");
    assert!((check.bounds.origin.y.0 - settings.bounds.origin.y.0).abs() < 1.0);
    assert!(settings.bounds.origin.x.0 > check.bounds.origin.x.0);
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    assert_eq!(view_text(&app, "id:settings-title"), "Settings");
    assert_eq!(view_text(&app, "id:settings-close"), "Close");
    assert_eq!(
        view_text(&app, "id:settings-color-scheme-title"),
        "Color scheme"
    );
    assert_eq!(
        view_text(&app, "id:settings-status-kind"),
        "root-unavailable"
    );
    assert_eq!(
        view_text(&app, "id:settings-save-status"),
        ROOT_UNAVAILABLE_TEXT
    );
    assert!(app.screen().matches("role:radiogroup[Color scheme]")?);
    for (selector, name) in [
        ("id:settings-color-system", "System"),
        ("id:settings-color-light", "Light"),
        ("id:settings-color-dark", "Dark"),
    ] {
        let node = app
            .screen()
            .accessibility(Some(selector))?
            .expect("radio node");
        assert_eq!(node.role, Some(nsh_core::AccessibilityRole::Radio));
        assert_eq!(node.name, name);
        assert!(node.disabled, "{selector} disabled without root");
    }
    let system = app
        .screen()
        .accessibility(Some("id:settings-color-system"))?
        .expect("system radio");
    assert_eq!(system.name, "System");
    assert_eq!(system.checked, Some(nsh_core::Checked::True));
    assert!(!app.screen().matches("id:settings-retry")?);
    app.press("id:settings-close")?;
    app.wait_for_gone("id:settings-panel", std::time::Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().matches("id:settings-open")?);
    Ok(())
}

#[test]
fn authorized_root_defaults_then_saves_light_and_dark_with_real_file() -> Result<(), String> {
    let base = fresh_base("light-dark");
    prepare_existing_root(&base);
    let mut app = start_root_app(&base, 10)?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(
        &mut app,
        "default",
        "Using the default appearance settings. Changes will create settings.json.",
    )?;
    assert!(!settings_path(&base).exists());
    assert!(app.screen().enabled("id:settings-color-light")?);
    app.press("id:settings-color-light")?;
    wait_status(
        &mut app,
        "saved",
        "Appearance settings saved to the data folder.",
    )?;
    assert_settings_file(
        &base,
        br##"{"colorScheme":"light","schema":1,"themeId":"builtin"}"##,
    )?;
    let light = app
        .screen()
        .accessibility(Some("id:settings-color-light"))?
        .expect("light");
    assert_eq!(light.checked, Some(nsh_core::Checked::True));
    let light_bg = background_color(&app);
    app.press("id:settings-color-dark")?;
    wait_status(
        &mut app,
        "saved",
        "Appearance settings saved to the data folder.",
    )?;
    assert_settings_file(
        &base,
        br##"{"colorScheme":"dark","schema":1,"themeId":"builtin"}"##,
    )?;
    let dark_bg = background_color(&app);
    assert_ne!(
        light_bg, dark_bg,
        "NSH appearance must change the root colors"
    );
    assert_eq!(light_bg, Some(0xfbfaf6ff));
    assert_eq!(dark_bg, Some(0x171714ff));
    for selector in [
        "id:settings-panel",
        "id:settings-title",
        "id:settings-status-kind",
        "id:settings-save-status",
        "id:settings-close",
        "id:settings-color-system",
        "id:settings-color-light",
        "id:settings-color-dark",
    ] {
        assert_visible_layout(&app, selector)?;
    }
    Ok(())
}
