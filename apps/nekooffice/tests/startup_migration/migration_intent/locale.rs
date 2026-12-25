use super::support::*;
use super::wait_present;
use super::*;

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId, ResolvedCatalog};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};

struct FixedLocale(&'static str);

impl SystemLocalePort for FixedLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![LanguageTag::parse(self.0).expect("tag")])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

fn res(locale: &str) -> ResolvedCatalog {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).expect("tag"))
        .expect("resolve")
}

fn copy(res: &ResolvedCatalog, id: MessageId) -> String {
    res.render(&Message::new(id)).expect("message")
}

fn start_locale(props: AppProps, locale: &'static str) -> Result<Headless, String> {
    let props = props.with_system_locale_port(Arc::new(FixedLocale(locale)));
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

#[test]
fn migration_intent_confirm_copy_is_localized_in_six_locales() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let res = res(locale);
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
        let mut app = start_locale(props_with_marker(valid_plan(), &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            INTENT_ACTION,
            &copy(&res, MessageId::MigrationIntentAction),
        )?;
        app.press(INTENT_ACTION)?;
        wait_present(&mut app, CONFIRM_PANEL)?;
        for (selector, id) in [
            (CONFIRM_TITLE, MessageId::MigrationIntentConfirmTitle),
            (CONFIRM_NOTE, MessageId::MigrationIntentConfirmNote),
            (SOURCE_LABEL, MessageId::StartupLegacyFolderUnverified),
            (TARGET_LABEL, MessageId::MigrationIntentTargetLabel),
            (MARKER_LABEL, MessageId::MigrationIntentMarkerLabel),
            (IMPACT, MessageId::MigrationIntentImpact),
            (CONFIRM_BUTTON, MessageId::MigrationIntentConfirmAction),
            (CONFIRM_CANCEL, MessageId::DataLocationCancel),
            (CONFIRM_CLOSE, MessageId::Close),
        ] {
            wait_text(&mut app, selector, &copy(&res, id))?;
        }
        assert_eq!(
            view_text(&app, SOURCE),
            "/tmp/nko129-app-xdg/dev.nekowite.app"
        );
        assert_eq!(view_text(&app, TARGET), "/tmp/nko129-app-xdg/nekooffice");
        assert_eq!(port.bind_count(), 0);
        app.press(CONFIRM_CANCEL)?;
        wait_present(&mut app, DATA_LOCATION_PANEL)?;
        assert!(!app.screen().matches(CONFIRM_PANEL)?);
    }
    Ok(())
}

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

struct MutableLocale {
    tag: Arc<Mutex<String>>,
    calls: Arc<AtomicUsize>,
}

impl SystemLocalePort for MutableLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let tag = self.tag.lock().expect("tag").clone();
        SystemLocaleRead::Candidates(vec![LanguageTag::parse(&tag).expect("tag")])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

fn wait_id(
    app: &mut Headless,
    selector: &str,
    res: &ResolvedCatalog,
    id: MessageId,
) -> Result<(), String> {
    wait_text(app, selector, &copy(res, id))
}

#[test]
fn gated_running_cancel_close_and_outcome_titles_are_localized() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let res = res(locale);
        let fixture = Fixture::new("locale-running");
        let base = fixture.base("xdg");
        let plan = plan_for_base(&base);
        let gate = CallGate::new();
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeMarkerSlotPort::new(
            vec![BindStep::BlockedDelegate { gate: gate.clone() }],
            vec![InspectStep::Delegate],
        );
        let mut app = start_locale(props_with_marker(plan, &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_id(
            &mut app,
            INTENT_ACTION,
            &res,
            MessageId::MigrationIntentAction,
        )?;
        app.press(INTENT_ACTION)?;
        wait_present(&mut app, CONFIRM_PANEL)?;
        app.press(CONFIRM_BUTTON)?;
        wait_present(&mut app, RUNNING_PANEL)?;
        for (selector, id) in [
            (RUNNING_TITLE, MessageId::MigrationIntentRunningTitle),
            (RUNNING_MESSAGE, MessageId::MigrationIntentRunningMessage),
            (RUNNING_NOTE, MessageId::StartupRunningNoteWrite),
            (RUNNING_CANCEL, MessageId::DataLocationCancel),
            (RUNNING_CLOSE, MessageId::Close),
        ] {
            wait_id(&mut app, selector, &res, id)?;
        }
        assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
        app.press(RUNNING_CANCEL)?;
        wait_id(
            &mut app,
            RUNNING_MESSAGE,
            &res,
            MessageId::MigrationIntentRunningCancelRequested,
        )?;
        gate.release();
        wait_present(&mut app, OUTCOME_PANEL)?;
        wait_id(
            &mut app,
            OUTCOME_TITLE,
            &res,
            MessageId::MigrationIntentOutcomeNotRecorded,
        )?;
        assert!(
            view_text(&app, OUTCOME_MESSAGE).contains("cancelled before the marker was published")
        );
        wait_id(&mut app, RECHECK, &res, MessageId::HomeCheckDataLocations)?;
        wait_id(&mut app, OUTCOME_CLOSE, &res, MessageId::Close)?;
        app.press(OUTCOME_CLOSE)?;
        app.wait_for("id:page-home")?;
    }
    Ok(())
}

#[test]
fn live_switch_updates_confirm_copy_without_state_change() -> Result<(), String> {
    let en = res("en");
    let ja = res("ja");
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let props = props_with_marker(valid_plan(), &probe, &port).with_system_locale_port(Arc::new(
        MutableLocale {
            tag: tag.clone(),
            calls: calls.clone(),
        },
    ));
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
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_id(
        &mut app,
        INTENT_ACTION,
        &en,
        MessageId::MigrationIntentAction,
    )?;
    app.press(INTENT_ACTION)?;
    wait_id(
        &mut app,
        CONFIRM_TITLE,
        &en,
        MessageId::MigrationIntentConfirmTitle,
    )?;
    *tag.lock().expect("tag") = "ja".to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    wait_id(
        &mut app,
        CONFIRM_TITLE,
        &ja,
        MessageId::MigrationIntentConfirmTitle,
    )?;
    wait_id(
        &mut app,
        CONFIRM_NOTE,
        &ja,
        MessageId::MigrationIntentConfirmNote,
    )?;
    wait_id(&mut app, IMPACT, &ja, MessageId::MigrationIntentImpact)?;
    wait_id(&mut app, CONFIRM_CANCEL, &ja, MessageId::DataLocationCancel)?;
    assert_eq!(
        view_text(&app, SOURCE),
        "/tmp/nko129-app-xdg/dev.nekowite.app"
    );
    assert_eq!(port.bind_count(), 0);
    app.press(CONFIRM_CANCEL)?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;
    Ok(())
}

fn assert_fit(app: &Headless, panel: &str, buttons: &[&str]) -> Result<(), String> {
    let check = |selector: &str| -> Result<(), String> {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing {selector}"))?;
        assert!(!layout.hidden && !layout.clipped, "{selector}");
        let b = layout.bounds;
        assert!(
            b.origin.x.0 >= 0.0 && b.origin.y.0 >= 0.0,
            "{selector}: {b:?}"
        );
        assert!(b.origin.x.0 + b.size.width.0 <= 420.0, "{selector}: {b:?}");
        assert!(b.origin.y.0 + b.size.height.0 <= 640.0, "{selector}: {b:?}");
        Ok(())
    };
    check(panel)?;
    let mut prev: Option<(f32, f32)> = None;
    for selector in buttons {
        check(selector)?;
        let origin = app
            .screen()
            .layout(selector)?
            .expect("layout")
            .bounds
            .origin;
        let now = (origin.x.0, origin.y.0);
        if let Some(p) = prev {
            assert!(
                if (p.1 - now.1).abs() < 0.5 {
                    now.0 > p.0
                } else {
                    now.1 > p.1
                },
                "{selector} out of order"
            );
        }
        prev = Some(now);
    }
    Ok(())
}

#[test]
fn es_ja_420px_migration_intent_confirm_running_outcome_stay_reachable() -> Result<(), String> {
    for locale in ["ja", "es"] {
        let res = res(locale);
        let fixture = Fixture::new("locale-layout");
        let base = fixture.base("xdg");
        let plan = plan_for_base(&base);
        let gate = CallGate::new();
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeMarkerSlotPort::new(
            vec![BindStep::BlockedDelegate { gate: gate.clone() }],
            vec![InspectStep::Delegate],
        );
        let props = props_with_marker(plan, &probe, &port)
            .with_system_locale_port(Arc::new(FixedLocale(locale)));
        let config = EngineConfig {
            viewport: Size::new(Points(420.0), Points(640.0)),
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
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, INTENT_ACTION)?;
        app.press(INTENT_ACTION)?;
        wait_present(&mut app, CONFIRM_PANEL)?;
        assert_fit(
            &app,
            CONFIRM_PANEL,
            &[CONFIRM_BUTTON, CONFIRM_CANCEL, CONFIRM_CLOSE],
        )?;
        app.press(CONFIRM_BUTTON)?;
        wait_present(&mut app, RUNNING_PANEL)?;
        assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
        assert_fit(&app, RUNNING_PANEL, &[RUNNING_CANCEL, RUNNING_CLOSE])?;
        wait_id(
            &mut app,
            RUNNING_TITLE,
            &res,
            MessageId::MigrationIntentRunningTitle,
        )?;
        gate.release();
        wait_present(&mut app, OUTCOME_PANEL)?;
        assert_fit(&app, OUTCOME_PANEL, &[RECHECK, OUTCOME_CLOSE])?;
        wait_id(&mut app, OUTCOME_CLOSE, &res, MessageId::Close)?;
    }
    Ok(())
}

#[test]
fn recorded_already_recorded_and_not_confirmed_titles_localize_headless() -> Result<(), String> {
    use std::fs;
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let res = res(locale);

        let fixture = Fixture::new("locale-recorded");
        let base = fixture.base("xdg");
        let plan = plan_for_base(&base);
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], Vec::new());
        let mut app = start_locale(props_with_marker(plan, &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, INTENT_ACTION)?;
        app.press(INTENT_ACTION)?;
        wait_present(&mut app, CONFIRM_PANEL)?;
        app.press(CONFIRM_BUTTON)?;
        wait_present(&mut app, OUTCOME_PANEL)?;
        wait_id(
            &mut app,
            OUTCOME_TITLE,
            &res,
            MessageId::MigrationIntentOutcomeRecorded,
        )?;
        assert!(
            view_text(&app, OUTCOME_MESSAGE)
                .contains("A pending migration intent marker was recorded")
        );

        let fixture = Fixture::new("locale-already");
        let base = fixture.base("xdg");
        let plan = plan_for_base(&base);
        let matching = encode_marker_record(&plan, 1, 2);
        fs::write(marker_path(&base), &matching).expect("prewrite marker");
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeMarkerSlotPort::new(
            vec![BindStep::Delegate],
            vec![InspectStep::Outcome(present(matching))],
        );
        let mut app = start_locale(props_with_marker(plan, &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, INTENT_ACTION)?;
        app.press(INTENT_ACTION)?;
        wait_present(&mut app, CONFIRM_PANEL)?;
        app.press(CONFIRM_BUTTON)?;
        wait_present(&mut app, OUTCOME_PANEL)?;
        wait_id(
            &mut app,
            OUTCOME_TITLE,
            &res,
            MessageId::MigrationIntentOutcomeAlreadyRecorded,
        )?;

        let fixture = Fixture::new("locale-unconfirmed");
        let base = fixture.base("xdg");
        let plan = plan_for_base(&base);
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeMarkerSlotPort::new(
            vec![BindStep::Delegate],
            vec![InspectStep::Outcome(present(other_record_bytes("changed")))],
        );
        let mut app = start_locale(props_with_marker(plan, &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, INTENT_ACTION)?;
        app.press(INTENT_ACTION)?;
        wait_present(&mut app, CONFIRM_PANEL)?;
        app.press(CONFIRM_BUTTON)?;
        wait_present(&mut app, OUTCOME_PANEL)?;
        wait_id(
            &mut app,
            OUTCOME_TITLE,
            &res,
            MessageId::MigrationIntentOutcomeNotConfirmed,
        )?;
    }
    Ok(())
}
