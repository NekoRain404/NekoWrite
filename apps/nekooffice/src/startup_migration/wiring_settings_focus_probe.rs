//! Helper-only wiring probe: the real SettingsUi schedules its focus return,
//! then this probe reopens the panel before that after_render callback runs.

use std::rc::Rc;
use std::sync::Arc;

use crate::appearance::AppearanceService;
use crate::fonts::FontService;
use crate::localization::LocaleService;
use crate::route::HOME_ROUTE_ID;
use crate::settings::SettingsUi;
use crate::startup_migration::RootSession;
use nekooffice_platform::LinuxSystemLocalePort;
use nekooffice_platform::linux_fonts::LinuxFontCatalog;
use nekooffice_platform::system_appearance::UnavailableSystemAppearancePort;
use nsh_base::button;
use nsh_core::element::Root;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

fn probe_settings() -> SettingsUi {
    let appearance = AppearanceService::new(Arc::new(UnavailableSystemAppearancePort));
    let locale = LocaleService::new(Arc::new(LinuxSystemLocalePort::new()));
    let font = FontService::new(Arc::new(LinuxFontCatalog::environment()), "en".to_owned());
    SettingsUi::new(
        stored(RootSession::new()),
        signal(false),
        signal(HOME_ROUTE_ID),
        Rc::new(|| {}),
        Rc::new(|| {}),
        Rc::new(|| true),
        appearance,
        locale,
        font,
    )
}

#[component]
fn SettingsFocusReopenProbe() -> impl IntoElement {
    let settings = probe_settings();
    let sentinel_ref = element_ref();
    let status = signal(String::new());
    let sentinel_for_action = sentinel_ref;
    nsh_core::element::desktop::window()
        .id("settings-focus-reopen-probe")
        .title("Settings focus reopen probe")
        .content(move || {
            view()
                .child(
                    button()
                        .test_id("settings-probe-sentinel")
                        .element_ref(&sentinel_ref)
                        .on_press(move || status.set("sentinel".to_owned()))
                        .child(text("sentinel")),
                )
                .child(
                    button()
                        .test_id("settings-probe-opener")
                        .element_ref(&settings.settings_open_ref)
                        .on_press(move || status.set("opener".to_owned()))
                        .child(text("opener")),
                )
                .child(
                    button()
                        .test_id("settings-probe-close-reopen")
                        .on_press(move || {
                            sentinel_for_action.focus();
                            // Close schedules focus; reopening in the same
                            // event must advance the generation before render.
                            settings.open_panel();
                            settings.close_panel();
                            settings.open_panel();
                        })
                        .child(text("close-reopen")),
                )
                .child(text(move || status.get()).test_id("settings-probe-status"))
                .child(
                    text(move || settings.panel_visible.get().to_string())
                        .test_id("settings-probe-visible"),
                )
        })
}

#[test]
fn reopen_before_after_render_keeps_focus_on_other_control() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<SettingsFocusReopenProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:settings-probe-close-reopen")?;
    app.press("id:settings-probe-close-reopen")?;
    // The opener is deliberately rendered even while open in this probe, so
    // an unguarded stale callback would steal focus from the sentinel.
    app.press_key("space")?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let status = app
            .screen()
            .accessibility(Some("id:settings-probe-status"))?
            .map(|node| node.name)
            .unwrap_or_default();
        if status == "sentinel" {
            break;
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!("focus was stolen; status={status:?}"));
        }
        app.next_change(std::time::Duration::from_millis(20))?;
    }
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-probe-visible"))?
            .expect("visible node")
            .name,
        "true"
    );
    Ok(())
}
