use super::*;
use std::sync::Arc;
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId};
use nekooffice_platform::ExistingFileCheckOutcome as Outcome;
use nekooffice_platform::SelectedFileWriteOutcome;
use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome as ReplaceOutcome;
use nekooffice_platform::save_history::HistoryConfirmOutcome;
use nekooffice_platform::system_locale::SystemLocalePort;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};

use crate::history_fixture::FakeHistory;
use crate::save_existing::{
    ExistingStep, FakeExistingPort, FakeReplacePort, ReplaceStep, fresh_baseline,
};

fn localized(locale: &str, id: MessageId) -> String {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).unwrap())
        .expect("resolve")
        .render(&Message::new(id))
        .expect("render")
}

fn start_sized(
    locale: Arc<dyn SystemLocalePort>,
    width: f32,
    selected_steps: Vec<PortStep>,
    existing_steps: Vec<ExistingStep>,
    replace_steps: Vec<ReplaceStep>,
    history: Arc<FakeHistory>,
) -> Result<(Headless, FakePort, FakeExistingPort, FakeReplacePort), String> {
    let selected = FakePort::new(selected_steps);
    let existing = FakeExistingPort::new(existing_steps);
    let replace = FakeReplacePort::new(replace_steps);
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let selected_port: Arc<dyn SelectedFilePort> = Arc::new(selected.clone());
    let existing_port: Arc<dyn nekooffice_platform::ExistingFileCheckPort> =
        Arc::new(existing.clone());
    let replace_port: Arc<dyn nekooffice_platform::existing_file_replace::ExistingFileReplacePort> =
        Arc::new(replace.clone());
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_system_locale_port(locale)
        .with_selected_file_port(selected_port)
        .with_existing_file_port(existing_port)
        .with_existing_file_replace_port(replace_port)
        .with_history_access(history);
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
    Ok((app, selected, existing, replace))
}

fn assert_state(
    app: &Headless,
    width: f32,
    visible: &[&str],
    absent: &[&str],
) -> Result<(), String> {
    for selector in visible {
        layout_inside(app, selector, width)?;
        assert!(
            !view_text(app, selector).is_empty(),
            "{selector} text empty at {width}"
        );
    }
    for selector in absent {
        assert!(
            !present(app, selector)?,
            "{selector} unexpectedly present at {width}"
        );
    }
    Ok(())
}

fn assert_row_order(app: &Headless, selectors: &[&str]) -> Result<(), String> {
    let mut previous: Option<(f32, f32)> = None;
    for selector in selectors {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("{selector} has no layout"))?;
        let origin = layout.bounds.origin;
        let center_y = origin.y.0 + layout.bounds.size.height.0 / 2.0;
        let now = (origin.x.0, center_y);
        if let Some(prev) = previous {
            assert!(
                (prev.1 - now.1).abs() <= 1.0,
                "{selector} must stay on one line: prev={prev:?} now={now:?}"
            );
            assert!(
                now.0 > prev.0,
                "{selector} must keep order: prev={prev:?} now={now:?}"
            );
        }
        previous = Some(now);
    }
    Ok(())
}

fn assert_below(app: &Headless, lower: &str, upper: &str) -> Result<(), String> {
    let lower_layout = app
        .screen()
        .layout(lower)?
        .ok_or_else(|| format!("{lower} has no layout"))?;
    let upper_layout = app
        .screen()
        .layout(upper)?
        .ok_or_else(|| format!("{upper} has no layout"))?;
    let lower_y = lower_layout.bounds.origin.y.0;
    let upper_bottom = upper_layout.bounds.origin.y.0 + upper_layout.bounds.size.height.0;
    assert!(
        lower_y >= upper_bottom - 0.5,
        "{lower} must be below {upper}: lower={lower_y} upper_bottom={upper_bottom}"
    );
    Ok(())
}

fn assert_save_row(app: &Headless, width: f32) -> Result<(), String> {
    if width < 960.0 {
        return Ok(());
    }
    if present(app, "id:note-save-reason")? {
        assert_row_order(
            app,
            &[
                "id:note-save",
                "id:note-save-history",
                "id:note-save-reason",
            ],
        )
    } else {
        assert_row_order(app, &["id:note-save", "id:note-save-history"])
    }
}

fn assert_feedback_below_controls(app: &Headless, feedback: &str) -> Result<(), String> {
    let row = if present(app, "id:note-save-reason")? {
        "id:note-save-reason"
    } else {
        "id:note-save"
    };
    assert_below(app, feedback, row)
}

fn assert_close_prompt_order(app: &Headless, width: f32) -> Result<(), String> {
    if width < 960.0 {
        return Ok(());
    }
    assert_row_order(
        app,
        &[
            "id:note-close-save",
            "id:note-close-save-copy",
            "id:note-close-discard",
            "id:note-close-cancel",
        ],
    )
}

fn check_locale_width(locale: &'static str, width: f32) -> Result<(), String> {
    let history = Arc::new(FakeHistory::default_success());
    history.push_confirm(HistoryConfirmOutcome::PendingReconcile);
    let gate = Gate::new();
    let release = ReleaseOnDrop(gate.clone());
    let baseline = fresh_baseline("note-save-layout");
    let (mut app, selected, _existing, replace) = start_sized(
        Arc::new(FixedLocale(locale)),
        width,
        vec![PortStep::Blocked {
            gate,
            outcome: SelectedFileWriteOutcome::Created,
        }],
        vec![
            ExistingStep::Immediate(Outcome::MatchesBaseline),
            ExistingStep::Immediate(Outcome::MatchesBaseline),
            ExistingStep::Immediate(Outcome::MatchesBaseline),
        ],
        vec![
            ReplaceStep::Immediate(ReplaceOutcome::UnsafeMetadata),
            ReplaceStep::Immediate(ReplaceOutcome::Replaced { baseline }),
            ReplaceStep::Immediate(ReplaceOutcome::Unknown),
        ],
        history,
    )?;

    new_note(&mut app, false)?;
    app.wait_for("id:note-editor")?;
    assert_state(
        &app,
        width,
        &["id:note-save", "id:note-save-history"],
        &[
            "id:note-save-reason",
            "id:note-save-pending",
            "id:note-save-running",
            "id:note-save-status",
            "id:note-save-error",
            "id:note-save-history-warning",
        ],
    )?;
    assert_save_row(&app, width)?;

    paste(&mut app, "draft")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_state(
        &app,
        width,
        &[
            "id:note-close-prompt",
            "id:note-close-prompt-title",
            "id:note-close-save-reason",
        ],
        &["id:note-close-blocked"],
    )?;
    assert_close_prompt_order(&app, width)?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;

    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    app.wait_for("id:note-save-running")?;
    assert!(selected.wait_calls(1, Duration::from_secs(5)));
    assert_state(
        &app,
        width,
        &[
            "id:note-save",
            "id:note-save-history",
            "id:note-save-reason",
            "id:note-save-running",
        ],
        &[
            "id:note-save-status",
            "id:note-save-error",
            "id:note-save-pending",
            "id:note-save-history-warning",
        ],
    )?;
    assert_save_row(&app, width)?;
    assert_feedback_below_controls(&app, "id:note-save-running")?;
    drop(release);

    wait_save_status(&mut app, &localized(locale, MessageId::NoteSaveSaved))?;
    assert_state(
        &app,
        width,
        &[
            "id:note-save",
            "id:note-save-history",
            "id:note-save-reason",
            "id:note-save-status",
        ],
        &[
            "id:note-save-running",
            "id:note-save-error",
            "id:note-save-pending",
            "id:note-save-history-warning",
        ],
    )?;
    assert_save_row(&app, width)?;
    assert_feedback_below_controls(&app, "id:note-save-status")?;

    paste(&mut app, "changed")?;
    app.press("id:note-save")?;
    wait_save_error(
        &mut app,
        &localized(locale, MessageId::NoteReplaceUnsafeMetadata),
    )?;
    assert_state(
        &app,
        width,
        &["id:note-save", "id:note-save-history", "id:note-save-error"],
        &[
            "id:note-save-reason",
            "id:note-save-status",
            "id:note-save-running",
            "id:note-save-pending",
            "id:note-save-history-warning",
        ],
    )?;
    assert_save_row(&app, width)?;
    assert_feedback_below_controls(&app, "id:note-save-error")?;
    assert_eq!(replace.call_count(), 1);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_state(
        &app,
        width,
        &[
            "id:note-close-prompt",
            "id:note-close-prompt-title",
            "id:note-close-save-reason",
        ],
        &["id:note-close-blocked"],
    )?;
    assert_close_prompt_order(&app, width)?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;

    app.press("id:note-save")?;
    wait_save_status(&mut app, &localized(locale, MessageId::NoteReplaceSaved))?;
    app.wait_for("id:note-save-history-warning")?;
    wait_text(
        &mut app,
        "id:note-save-history-warning",
        &localized(locale, MessageId::NoteReplaceHistoryPendingWarning),
    )?;
    assert_state(
        &app,
        width,
        &[
            "id:note-save",
            "id:note-save-history",
            "id:note-save-reason",
            "id:note-save-status",
            "id:note-save-history-warning",
        ],
        &[
            "id:note-save-error",
            "id:note-save-running",
            "id:note-save-pending",
        ],
    )?;
    assert_save_row(&app, width)?;
    assert_feedback_below_controls(&app, "id:note-save-status")?;
    assert_below(&app, "id:note-save-history-warning", "id:note-save-status")?;

    paste(&mut app, "locked")?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, &localized(locale, MessageId::NoteReplaceUnknown))?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-blocked")?;
    wait_text(
        &mut app,
        "id:note-close-blocked",
        &localized(locale, MessageId::NoteCloseBlockedReconcile),
    )?;
    assert_state(
        &app,
        width,
        &["id:note-close-blocked", "id:note-save-reason"],
        &["id:note-close-prompt"],
    )?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    Ok(())
}

#[test]
fn app_root_save_and_close_feedback_fit_six_locales_at_420_and_960() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        for width in [420.0_f32, 960.0] {
            check_locale_width(locale, width)?;
        }
    }
    Ok(())
}
