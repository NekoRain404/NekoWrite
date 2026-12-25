use super::support::*;
use super::wait_present;
use super::*;
use std::sync::Arc;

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

fn copy_arg(res: &ResolvedCatalog, id: MessageId, name: &'static str, value: &str) -> String {
    res.render(&Message::with_text(id, name, value))
        .expect("message")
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
fn reconciliation_fixed_copy_is_localized_in_six_locales() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let res = res(locale);
        let plan = current_plan();
        let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
        let port = FakeSlot::new(vec![InspectStep::Result(present_bytes(record_bytes_for(
            &plan,
        )))]);
        let mut app = start_locale(props(plan, &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            ACTION,
            &copy(&res, MessageId::DataLocationReviewIntent),
        )?;
        app.press(ACTION)?;
        wait_present(&mut app, PANEL)?;
        wait_present(&mut app, OUTCOME_PANEL)?;
        for (selector, id) in [
            (TITLE, MessageId::ReconciliationTitle),
            (NOTE, MessageId::ReconciliationNote),
            (
                CURRENT_SOURCE_LABEL,
                MessageId::ReconciliationCurrentSourceLabel,
            ),
            (
                CURRENT_TARGET_LABEL,
                MessageId::ReconciliationCurrentTargetLabel,
            ),
            (MARKER_LABEL, MessageId::ReconciliationMarkerLabel),
            (
                RECORD_SOURCE_LABEL,
                MessageId::ReconciliationRecordSourceLabel,
            ),
            (
                RECORD_TARGET_LABEL,
                MessageId::ReconciliationRecordTargetLabel,
            ),
            (RECHECK, MessageId::HomeCheckDataLocations),
            (CLOSE, MessageId::Close),
        ] {
            wait_text(&mut app, selector, &copy(&res, id))?;
        }
        let copy_label = copy(&res, MessageId::ReconciliationCopyReview);
        wait_text(&mut app, "id:reconciliation-copy-report", &copy_label)?;
        assert_eq!(view_text(&app, STATUS), MATCHES_CURRENT_TEXT);
        assert_eq!(
            view_text(&app, RECORD_SOURCE),
            "/tmp/nko-reconciliation-app-xdg/dev.nekowite.app"
        );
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

fn start_reconcile(
    locale_port: Arc<dyn SystemLocalePort>,
    width: f32,
    gate: Arc<CallGate>,
) -> Result<(Headless, Arc<FakeSlot>), String> {
    let plan = current_plan();
    let bytes = record_bytes_for(&plan);
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeSlot::new(vec![InspectStep::Blocked {
        gate: gate.clone(),
        outcome: present_bytes(bytes),
    }]);
    let props = props(plan, &probe, &port).with_system_locale_port(locale_port);
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(640.0)),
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
    wait_present(&mut app, ACTION)?;
    app.press(ACTION)?;
    wait_present(&mut app, PANEL)?;
    Ok((app, port))
}

#[test]
fn reconciliation_gated_running_copy_cancel_close_and_outcome_are_localized() -> Result<(), String>
{
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let res = res(locale);
        let gate = CallGate::new();
        let (mut app, port) = start_reconcile(Arc::new(FixedLocale(locale)), 960.0, gate.clone())?;
        assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
        for (selector, id) in [
            (RUNNING_MESSAGE, MessageId::ReconciliationRunningMessage),
            (RUNNING_NOTE, MessageId::StartupRunningNoteRead),
            (RUNNING_CLOSE, MessageId::Close),
            (TITLE, MessageId::ReconciliationTitle),
            (NOTE, MessageId::ReconciliationNote),
        ] {
            wait_id(&mut app, selector, &res, id)?;
        }
        assert_eq!(port.inspect_count(), 1);
        gate.release();
        wait_present(&mut app, OUTCOME_PANEL)?;
        for (selector, id) in [
            (
                RECORD_SOURCE_LABEL,
                MessageId::ReconciliationRecordSourceLabel,
            ),
            (
                RECORD_TARGET_LABEL,
                MessageId::ReconciliationRecordTargetLabel,
            ),
            (RECHECK, MessageId::HomeCheckDataLocations),
            (CLOSE, MessageId::Close),
        ] {
            wait_id(&mut app, selector, &res, id)?;
        }
        let copy = copy(&res, MessageId::ReconciliationCopyReview);
        wait_text(&mut app, "id:reconciliation-copy-report", &copy)?;
        assert_eq!(view_text(&app, STATUS), MATCHES_CURRENT_TEXT);
        wait_text(
            &mut app,
            RECORD_FORMAT,
            &copy_arg(
                &res,
                MessageId::ReconciliationRecordFormat,
                "format",
                "pending_migration_intent schema 1",
            ),
        )?;
        wait_text(
            &mut app,
            RECORD_CONFIRMATION,
            &copy_arg(
                &res,
                MessageId::ReconciliationRecordConfirmation,
                "version",
                "nko129-record-migration-intent-v1",
            ),
        )?;
    }
    Ok(())
}

#[test]
fn reconciliation_live_switch_updates_running_and_outcome_copy() -> Result<(), String> {
    let en = res("en");
    let ja = res("ja");
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let gate = CallGate::new();
    let (mut app, _port) = start_reconcile(
        Arc::new(MutableLocale {
            tag: tag.clone(),
            calls,
        }),
        960.0,
        gate.clone(),
    )?;
    assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
    wait_id(
        &mut app,
        RUNNING_MESSAGE,
        &en,
        MessageId::ReconciliationRunningMessage,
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
        RUNNING_MESSAGE,
        &ja,
        MessageId::ReconciliationRunningMessage,
    )?;
    wait_id(
        &mut app,
        RUNNING_NOTE,
        &ja,
        MessageId::StartupRunningNoteRead,
    )?;
    wait_id(&mut app, RUNNING_CLOSE, &ja, MessageId::Close)?;
    gate.release();
    wait_present(&mut app, OUTCOME_PANEL)?;
    wait_id(
        &mut app,
        RECORD_SOURCE_LABEL,
        &ja,
        MessageId::ReconciliationRecordSourceLabel,
    )?;
    wait_id(&mut app, CLOSE, &ja, MessageId::Close)?;
    Ok(())
}

fn review_report(
    status: &str,
    source: &str,
    target: &str,
    format: &str,
    confirmation: &str,
) -> String {
    format!(
        "NekoOffice pending migration intent review (read-only)\nCurrent legacy location: /tmp/nko-reconciliation-app-xdg/dev.nekowite.app\nCurrent proposed location: /tmp/nko-reconciliation-app-xdg/nekooffice\nMarker: /tmp/nko-reconciliation-app-xdg/nekooffice.migration\nReview status: {status}\nRecorded legacy source: {source}\nRecorded proposed target: {target}\nRecord format: {format}\nConfirmation version: {confirmation}\nReport boundary: Read-only review; this report does not verify either location or authorize migration.\n"
    )
}

#[test]
fn reconciliation_dynamic_labels_live_switch_keeps_values_status_and_report_english()
-> Result<(), String> {
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let gate = CallGate::new();
    let (mut app, port) = start_reconcile(
        Arc::new(MutableLocale {
            tag: tag.clone(),
            calls,
        }),
        960.0,
        gate.clone(),
    )?;
    assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
    gate.release();
    wait_present(&mut app, OUTCOME_PANEL)?;
    for locale in ["zh-CN", "ja", "es", "en"] {
        *tag.lock().expect("tag") = locale.to_owned();
        app.set_environment("locale.background", |environment| {
            environment.lifecycle = nsh_core::platform::Lifecycle::Background;
        })?;
        app.set_environment("locale.active", |environment| {
            environment.lifecycle = nsh_core::platform::Lifecycle::Active;
        })?;
        let res = res(locale);
        for (selector, id) in [
            (TITLE, MessageId::ReconciliationTitle),
            (NOTE, MessageId::ReconciliationNote),
            (
                CURRENT_SOURCE_LABEL,
                MessageId::ReconciliationCurrentSourceLabel,
            ),
            (
                CURRENT_TARGET_LABEL,
                MessageId::ReconciliationCurrentTargetLabel,
            ),
            (MARKER_LABEL, MessageId::ReconciliationMarkerLabel),
            (
                RECORD_SOURCE_LABEL,
                MessageId::ReconciliationRecordSourceLabel,
            ),
            (
                RECORD_TARGET_LABEL,
                MessageId::ReconciliationRecordTargetLabel,
            ),
            (RECHECK, MessageId::HomeCheckDataLocations),
            (CLOSE, MessageId::Close),
        ] {
            wait_id(&mut app, selector, &res, id)?;
        }
        wait_text(
            &mut app,
            "id:reconciliation-copy-report",
            &copy(&res, MessageId::ReconciliationCopyReview),
        )?;
        wait_text(
            &mut app,
            RECORD_FORMAT,
            &copy_arg(
                &res,
                MessageId::ReconciliationRecordFormat,
                "format",
                "pending_migration_intent schema 1",
            ),
        )?;
        wait_text(
            &mut app,
            RECORD_CONFIRMATION,
            &copy_arg(
                &res,
                MessageId::ReconciliationRecordConfirmation,
                "version",
                "nko129-record-migration-intent-v1",
            ),
        )?;
        assert_eq!(view_text(&app, STATUS), MATCHES_CURRENT_TEXT);
        assert_eq!(
            view_text(&app, RECORD_SOURCE),
            "/tmp/nko-reconciliation-app-xdg/dev.nekowite.app"
        );
        assert_eq!(
            view_text(&app, RECORD_TARGET),
            "/tmp/nko-reconciliation-app-xdg/nekooffice"
        );
        assert_eq!(
            view_text(&app, CURRENT_SOURCE),
            "/tmp/nko-reconciliation-app-xdg/dev.nekowite.app"
        );
        assert_eq!(
            view_text(&app, CURRENT_TARGET),
            "/tmp/nko-reconciliation-app-xdg/nekooffice"
        );
    }
    let expected_report = review_report(
        MATCHES_CURRENT_TEXT,
        "/tmp/nko-reconciliation-app-xdg/dev.nekowite.app",
        "/tmp/nko-reconciliation-app-xdg/nekooffice",
        "pending_migration_intent schema 1",
        "nko129-record-migration-intent-v1",
    );
    app.press("id:reconciliation-copy-report")?;
    wait_until(
        &mut app,
        |app| app.screen().clipboard() == Some(expected_report.as_str()),
        "review report clipboard stays English",
    )?;
    assert_eq!(port.inspect_count(), 1);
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

fn assert_fields_fit(app: &Headless, selectors: &[&str]) -> Result<(), String> {
    for selector in selectors {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing {selector}"))?;
        assert!(!layout.hidden, "{selector}");
        let b = layout.bounds;
        assert!(
            b.origin.x.0 >= 0.0 && b.origin.x.0 + b.size.width.0 <= 420.0,
            "{selector}: {b:?}"
        );
    }
    Ok(())
}

#[test]
fn es_ja_420px_reconciliation_running_and_outcome_stay_reachable() -> Result<(), String> {
    for locale in ["ja", "es"] {
        let res = res(locale);
        let gate = CallGate::new();
        let (mut app, _port) = start_reconcile(Arc::new(FixedLocale(locale)), 420.0, gate.clone())?;
        assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
        assert_fit(&app, PANEL, &[RUNNING_CLOSE])?;
        assert_fields_fit(
            &app,
            &[
                CURRENT_SOURCE_LABEL,
                CURRENT_SOURCE,
                CURRENT_TARGET_LABEL,
                CURRENT_TARGET,
                MARKER_LABEL,
                MARKER_PATH,
                RUNNING_MESSAGE,
                RUNNING_NOTE,
            ],
        )?;
        gate.release();
        wait_present(&mut app, OUTCOME_PANEL)?;
        assert_fit(
            &app,
            PANEL,
            &["id:reconciliation-copy-report", RECHECK, CLOSE],
        )?;
        assert_fields_fit(
            &app,
            &[
                CURRENT_SOURCE_LABEL,
                CURRENT_SOURCE,
                CURRENT_TARGET_LABEL,
                CURRENT_TARGET,
                MARKER_LABEL,
                MARKER_PATH,
                RECORD_SOURCE_LABEL,
                RECORD_SOURCE,
                RECORD_TARGET_LABEL,
                RECORD_TARGET,
                RECORD_FORMAT,
                RECORD_CONFIRMATION,
            ],
        )?;
        wait_id(&mut app, CLOSE, &res, MessageId::Close)?;
        assert!(view_text(&app, STATUS).len() > 20);
    }
    Ok(())
}
