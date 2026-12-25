use super::*;
use std::sync::Arc;

use nekooffice_app::startup_migration::app_root;
use nekooffice_localization::MessageId;
use nsh_core::clipboard::{ClipboardBackend, MemoryClipboard};

fn start_locale_clipboard(
    props: AppProps,
    locale: &'static str,
    clipboard: Option<Arc<dyn ClipboardBackend>>,
) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        clipboard,
        ..EngineConfig::new(app_root(
            props.with_system_locale_port(Arc::new(FixedLocale(locale))),
        ))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

fn start_root(root: nsh_core::element::Root) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Terminal,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        clipboard: None,
        ..EngineConfig::new(root)
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

fn wait_copy_label(app: &mut Headless, locale: &str) -> Result<String, String> {
    let label = translated(locale, MessageId::DataLocationCopyReport);
    wait_text(app, "id:data-location-copy-report", &label)?;
    assert_eq!(acc_name(app, "id:data-location-copy-report")?, label);
    Ok(label)
}

#[test]
fn localized_copy_feedback_covers_written_requested_refused_and_ticket_exhausted()
-> Result<(), String> {
    let memory = Arc::new(MemoryClipboard::new(None));
    let clipboard: Arc<dyn ClipboardBackend> = memory.clone();
    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
    let mut app = start_locale_clipboard(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        "ja",
        Some(clipboard),
    )
    .map_err(|error| format!("written start: {error}"))?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_present(&mut app, "id:data-location-copy-report")?;
    wait_copy_label(&mut app, "ja")?;
    app.press("id:data-location-copy-report")?;
    wait_text(
        &mut app,
        "id:diagnostic-copy-status",
        &translated("ja", MessageId::DataLocationCopyStatusWritten),
    )?;
    let report = memory.text().expect("written report");
    assert!(report.contains("Summary: Review migration from the legacy location"));
    assert!(report.contains("- Legacy NekoOffice data location (XDG_DATA_HOME/dev.nekowite.app)"));
    assert!(!report.contains("旧版 NekoOffice"));
    assert!(!app.screen().matches("id:diagnostic-copy-pending")?);
    assert!(app.screen().enabled("id:data-location-copy-report")?);

    for locale in ["ja", "es"] {
        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_present(&mut app, "id:data-location-copy-report")?;
        wait_copy_label(&mut app, locale)?;
        app.press("id:data-location-copy-report")?;
        wait_text(
            &mut app,
            "id:diagnostic-copy-status",
            &translated(locale, MessageId::DataLocationCopyStatusRequested),
        )?;
        wait_present(&mut app, "id:diagnostic-copy-status")?;
        assert!(!app.screen().matches("id:diagnostic-copy-pending")?);
        assert!(!app.screen().matches("id:diagnostic-copy-error")?);
        assert!(app.screen().enabled("id:data-location-copy-report")?);
    }

    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
    let root = app_root(
        AppProps::new(valid_plan(), probe_arc(&probe))
            .with_system_locale_port(Arc::new(FixedLocale("ja"))),
    )
    .capabilities_json("{\"clipboard\":false}");
    let mut app = start_root(root).map_err(|error| format!("refused start: {error}"))?;
    app.set_clipboard(Some("keep-me".to_owned()));
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_copy_label(&mut app, "ja")?;
    app.press("id:data-location-copy-report")?;
    wait_text(
        &mut app,
        "id:diagnostic-copy-error",
        &translated("ja", MessageId::DataLocationCopyErrorClipboardRefused),
    )?;
    assert_eq!(app.screen().clipboard(), Some("keep-me"));
    assert!(app.screen().enabled("id:data-location-copy-report")?);

    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
    let props =
        AppProps::new(valid_plan(), probe_arc(&probe)).with_migration_intent_ticket_seed(u64::MAX);
    let mut app = start_locale(props, Arc::new(FixedLocale("es")), 960.0)
        .map_err(|error| format!("ticket start: {error}"))?;
    app.set_clipboard(Some("sentinel".to_owned()));
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_present(&mut app, "id:data-location-copy-report")?;
    wait_copy_label(&mut app, "es")?;
    app.press("id:data-location-copy-report")?;
    wait_text(
        &mut app,
        "id:diagnostic-copy-error",
        &translated("es", MessageId::DataLocationCopyErrorTicketExhausted),
    )?;
    assert_eq!(app.screen().clipboard(), Some("sentinel"));
    assert!(app.screen().enabled("id:data-location-copy-report")?);
    Ok(())
}

#[test]
fn localized_error_feedback_switches_live_and_keeps_clipboard_untouched() -> Result<(), String> {
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let port = Arc::new(MutableLocale {
        tag: Arc::clone(&tag),
        calls: Arc::clone(&calls),
    });
    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
    let props =
        AppProps::new(valid_plan(), probe_arc(&probe)).with_migration_intent_ticket_seed(u64::MAX);
    let mut app = start_locale(props, port, 960.0)?;
    app.set_clipboard(Some("sentinel".to_owned()));
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_present(&mut app, "id:data-location-copy-report")?;
    app.press("id:data-location-copy-report")?;
    wait_text(
        &mut app,
        "id:diagnostic-copy-error",
        &translated("en", MessageId::DataLocationCopyErrorTicketExhausted),
    )?;
    for locale in ["zh-CN", "ja", "es", "en"] {
        switch_to(&tag, &mut app, locale)?;
        wait_text(
            &mut app,
            "id:diagnostic-copy-error",
            &translated(locale, MessageId::DataLocationCopyErrorTicketExhausted),
        )?;
        wait_copy_label(&mut app, locale)?;
        assert_eq!(app.screen().clipboard(), Some("sentinel"));
        assert!(app.screen().enabled("id:data-location-copy-report")?);
    }
    Ok(())
}

#[test]
fn localized_feedback_clears_on_cancel_close_and_retry_without_clipboard_rollback()
-> Result<(), String> {
    for control in ["id:data-location-cancel", "id:data-location-close"] {
        let mut script = fixture_script(Fixture::Legacy);
        script.extend(fixture_script(Fixture::Legacy));
        let probe = Arc::new(ScriptedProbe::new(script));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale("ja")),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_present(&mut app, "id:data-location-copy-report")?;
        app.press("id:data-location-copy-report")?;
        wait_text(
            &mut app,
            "id:diagnostic-copy-status",
            &translated("ja", MessageId::DataLocationCopyStatusRequested),
        )?;
        let copied = app.screen().clipboard().expect("report").to_owned();
        app.press(control)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, "id:data-location-copy-report")?;
        assert!(!app.screen().matches("id:diagnostic-copy-status")?);
        assert!(!app.screen().matches("id:diagnostic-copy-pending")?);
        assert!(!app.screen().matches("id:diagnostic-copy-error")?);
        assert_eq!(app.screen().clipboard(), Some(copied.as_str()));
    }

    let mut script = fixture_script(Fixture::Legacy);
    script.extend(fixture_script(Fixture::Legacy));
    let probe = Arc::new(ScriptedProbe::new(script));
    let mut app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale("es")),
        960.0,
    )?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_present(&mut app, "id:data-location-copy-report")?;
    app.press("id:data-location-copy-report")?;
    wait_text(
        &mut app,
        "id:diagnostic-copy-status",
        &translated("es", MessageId::DataLocationCopyStatusRequested),
    )?;
    let copied = app.screen().clipboard().expect("report").to_owned();
    app.press("id:data-location-retry")?;
    wait_text(
        &mut app,
        "id:data-location-status-nekooffice",
        &translated("es", MessageId::DataLocationStatusAbsent),
    )?;
    wait_text(
        &mut app,
        "id:data-location-status-dev.nekowite.app",
        &translated("es", MessageId::DataLocationStatusPresentUnverified),
    )?;
    assert!(!app.screen().matches("id:diagnostic-copy-status")?);
    assert!(!app.screen().matches("id:diagnostic-copy-pending")?);
    assert!(!app.screen().matches("id:diagnostic-copy-error")?);
    assert_eq!(app.screen().clipboard(), Some(copied.as_str()));
    Ok(())
}
