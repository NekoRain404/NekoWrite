use super::*;
use std::path::PathBuf;
use std::sync::Arc;

use nekooffice_app::startup_migration::app_root;
use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use crate::save_copy::{FakePort, Gate, PortStep, VALID_PATH};

fn start_sized(
    locale: &'static str,
    width: f32,
    steps: Vec<PortStep>,
) -> Result<(Headless, FakePort), String> {
    let fake = FakePort::new(steps);
    let selected: Arc<dyn nekooffice_platform::SelectedFilePort> = Arc::new(fake.clone());
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_system_locale_port(Arc::new(FixedLocale(locale)))
        .with_selected_file_port(selected);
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
    Ok((app, fake))
}

fn assert_inside(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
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

fn assert_state_layout(app: &Headless, selectors: &[&str], width: f32) -> Result<(), String> {
    for selector in selectors {
        assert_inside(app, selector, width)?;
        assert!(
            !view_text(app, selector).is_empty(),
            "{selector} text empty"
        );
    }
    Ok(())
}

fn save_to(app: &mut Headless, path: &str) -> Result<(), String> {
    app.on_pick_save_path(Some(PathBuf::from(path)))?;
    Ok(())
}

#[test]
fn edit_actions_layout_fits_420_and_960_in_all_six_locales() -> Result<(), String> {
    for width in [420.0, 960.0] {
        for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
            let gate = Gate::new();
            let gate_prompt = Gate::new();
            let (mut app, fake) = start_sized(
                locale,
                width,
                vec![
                    PortStep::Blocked {
                        gate: gate.clone(),
                        outcome: SelectedFileWriteOutcome::Created,
                    },
                    PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
                    PortStep::Blocked {
                        gate: gate_prompt.clone(),
                        outcome: SelectedFileWriteOutcome::Created,
                    },
                    PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
                ],
            )?;
            new_note(&mut app, false)?;
            app.paste("id:note-editor", &nsh_core::PasteEvent::new("draft"))?;
            assert_state_layout(
                &app,
                &[
                    "id:note-undo",
                    "id:note-redo",
                    "id:note-rename",
                    "id:note-save-copy",
                ],
                width,
            )?;

            app.press("id:note-rename")?;
            app.wait_for("id:note-rename-input")?;
            app.clear("id:note-rename-input")?;
            app.press("id:note-rename-confirm")?;
            app.wait_for("id:note-rename-error")?;
            assert_state_layout(
                &app,
                &[
                    "id:note-rename-input",
                    "id:note-rename-confirm",
                    "id:note-rename-cancel",
                    "id:note-rename-error",
                ],
                width,
            )?;
            app.press("id:note-rename-cancel")?;
            app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;

            save_to(&mut app, VALID_PATH)?;
            app.press("id:note-save-copy")?;
            app.wait_for("id:note-save-copy-running")?;
            assert_state_layout(&app, &["id:note-save-copy-running"], width)?;
            gate.release();
            app.wait_for("id:note-save-copy-status")?;
            assert_state_layout(&app, &["id:note-save-copy-status"], width)?;
            app.press("id:note-save-copy")?;
            app.wait_for("id:note-save-copy-error")?;
            assert_state_layout(&app, &["id:note-save-copy-error"], width)?;

            app.press("id:note-tab-close-1")?;
            app.wait_for("id:note-close-prompt")?;
            save_to(&mut app, VALID_PATH)?;
            app.press("id:note-close-save-copy")?;
            app.wait_for("id:note-close-save-copy-running")?;
            assert_state_layout(&app, &["id:note-close-save-copy-running"], width)?;
            gate_prompt.release();
            app.wait_for("id:note-close-save-copy-status")?;
            assert_state_layout(&app, &["id:note-close-save-copy-status"], width)?;
            app.press("id:note-close-save-copy")?;
            app.wait_for("id:note-close-save-copy-error")?;
            assert_state_layout(&app, &["id:note-close-save-copy-error"], width)?;
            assert_eq!(fake.call_count(), 4, "{locale} {width}");
        }
    }
    Ok(())
}
