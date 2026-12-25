use super::*;
use std::sync::Arc;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_platform::SelectedFilePort;
use nekooffice_platform::SelectedFileWriteOutcome;
use nekooffice_platform::save_history::{
    HistoryListOutcome, HistoryProvenance, HistoryVersionId, HistoryVersionState,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};

use crate::save_copy::{FakePort, Gate, PortStep, ReleaseOnDrop, VALID_PATH};

fn layout_inside(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} hidden/clipped at {width}: {layout:?}"
    );
    let b = layout.bounds;
    assert!(
        b.size.width.0 > 0.0 && b.size.height.0 > 0.0,
        "{selector} zero size: {b:?}"
    );
    assert!(
        b.origin.x.0 >= -0.5
            && b.origin.y.0 >= -0.5
            && b.origin.x.0 + b.size.width.0 <= width + 0.5
            && b.origin.y.0 + b.size.height.0 <= 640.5,
        "{selector} outside {width}x640: {b:?}"
    );
    Ok(())
}

fn check_locale_width(locale: &'static str, width: f32) -> Result<(), String> {
    let (_dir, path) = fixture(&format!("layout-{locale}-{width}"), b"body");
    let history = Arc::new(FakeHistory::default_success());
    let current = history_summary(
        24,
        HistoryProvenance::CurrentDocument,
        HistoryVersionState::Unique,
    );
    let mut earlier = history_summary(
        9,
        HistoryProvenance::EarlierPathNeedConfirm,
        HistoryVersionState::Unreconciled,
    );
    earlier.sequence = 2;
    earlier.version_id =
        HistoryVersionId::new("00000000000000000002-00000000000000000000000000000000")
            .expect("version");
    history.push_list(HistoryListOutcome::Listed(vec![current, earlier]));
    let mut app = start_history_locale_app(
        &path,
        history,
        Arc::new(crate::FixedLocale(locale)),
        width,
        None,
    )?;
    layout_inside(&app, "id:note-save-history", width)?;
    layout_inside(&app, "id:note-save", width)?;
    let save = app
        .screen()
        .layout("id:note-save")?
        .expect("save layout")
        .bounds;
    let history_button = app
        .screen()
        .layout("id:note-save-history")?
        .expect("history layout")
        .bounds;
    assert!(
        (save.origin.y.0 - history_button.origin.y.0).abs() <= 1.0
            && history_button.origin.x.0 > save.origin.x.0,
        "{locale} {width}: save row order changed"
    );
    assert_eq!(
        acc(&app, "id:note-save-history")?,
        localized(locale, MessageId::NoteSaveHistoryAction)
    );
    open_history(&mut app)?;
    app.wait_for("id:note-save-history-row-0")?;
    app.wait_for("id:note-save-history-row-1")?;
    app.press("id:note-save-history-row-1")?;
    app.press("id:note-save-history-restore")?;
    app.wait_for("id:note-save-history-confirm")?;
    for selector in [
        "id:note-save-history-panel",
        "id:note-save-history-title",
        "id:note-save-history-description",
        "id:note-save-history-row-label-0",
        "id:note-save-history-row-provenance-1",
        "id:note-save-history-row-state-1",
        "id:note-save-history-confirm",
        "id:note-save-history-restore",
        "id:note-save-history-close",
    ] {
        layout_inside(&app, selector, width)?;
        assert!(!view_text(&app, selector).is_empty(), "{selector} empty");
    }
    Ok(())
}

fn start_blocked_save(width: f32) -> Result<(Headless, ReleaseOnDrop), String> {
    let gate = Gate::new();
    let release = ReleaseOnDrop(gate.clone());
    let fake = FakePort::new(vec![PortStep::Blocked {
        gate,
        outcome: SelectedFileWriteOutcome::Created,
    }]);
    let selected: Arc<dyn SelectedFilePort> = Arc::new(fake);
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(selected)
        .with_history_access(crate::history_fixture::fake_history())
        .with_system_locale_port(Arc::new(crate::FixedLocale("es")));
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
    crate::new_note(&mut app, false)?;
    crate::save_localization::paste(&mut app, "draft")?;
    app.on_pick_save_path(Some(std::path::PathBuf::from(VALID_PATH)))?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    Ok((app, release))
}

#[test]
fn es_history_button_single_line_at_960_and_reason_wraps_at_420() -> Result<(), String> {
    let (wide, _release) = start_blocked_save(960.0)?;
    let wide_history = wide
        .screen()
        .layout("id:note-save-history")?
        .expect("history layout");
    assert!(
        wide_history.bounds.size.height.0 <= 32.0,
        "es 960 history button must stay single-line: {:?}",
        wide_history.bounds
    );
    assert!(
        wide_history.bounds.size.width.0 >= 160.0,
        "es 960 history button must keep natural width: {:?}",
        wide_history.bounds
    );
    assert_eq!(
        acc(&wide, "id:note-save-history")?,
        localized("es", MessageId::NoteSaveHistoryAction)
    );

    let (narrow, _release) = start_blocked_save(420.0)?;
    let save = narrow
        .screen()
        .layout("id:note-save")?
        .expect("save layout");
    let history = narrow
        .screen()
        .layout("id:note-save-history")?
        .expect("history layout");
    let reason = narrow
        .screen()
        .layout("id:note-save-reason")?
        .expect("reason layout");
    assert!(
        (save.bounds.origin.y.0 - history.bounds.origin.y.0).abs() <= 1.0,
        "es 420 save and history must share one line: {:?} {:?}",
        save.bounds,
        history.bounds
    );
    assert!(
        save.bounds.size.height.0 <= 32.0 && history.bounds.size.height.0 <= 32.0,
        "es 420 buttons must stay single-line: {:?} {:?}",
        save.bounds,
        history.bounds
    );
    assert!(
        history.bounds.origin.x.0 > save.bounds.origin.x.0,
        "es 420 order changed: {:?} {:?}",
        save.bounds,
        history.bounds
    );
    assert!(
        reason.bounds.size.width.0 >= 200.0,
        "es 420 reason must get its own full line: {:?}",
        reason.bounds
    );
    assert!(
        reason.bounds.origin.y.0 >= history.bounds.origin.y.0 + history.bounds.size.height.0 - 0.5,
        "es 420 reason must wrap below buttons: {:?} {:?}",
        reason.bounds,
        history.bounds
    );
    layout_inside(&narrow, "id:note-save-running", 420.0)?;
    assert_eq!(
        acc(&narrow, "id:note-save-history")?,
        localized("es", MessageId::NoteSaveHistoryAction)
    );
    Ok(())
}

#[test]
fn app_root_history_panel_fits_six_locales_at_420_and_960() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        for width in [420.0_f32, 960.0] {
            check_locale_width(locale, width)
                .map_err(|error| format!("{locale} {width}: {error}"))?;
        }
    }
    Ok(())
}
