use super::*;
use std::time::Duration;

use crate::fake::{
    Gate, ReadReply, ReadStep, ReleaseOnDrop, WriteReply, WriteStep, baseline, document_bytes,
};
use nekooffice_platform::settings::{ColorSchemeChoice, SettingsFileRefusal};

fn is_editable(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().enabled(selector)
}

#[test]
fn stale_root_recheck_current_reacquires_and_recovers_settings() -> Result<(), String> {
    let seed = next_generation_seed();
    let base = fresh_base("stale-root-recover");
    prepare_existing_root(&base);
    let root_gate = Gate::new();
    let settings_gate = Gate::new();
    let fake = FakeSettingsPort::new(
        vec![
            initial_system(),
            ReadStep {
                gate: Some(settings_gate.clone()),
                reply: ReadReply::Present {
                    bytes: document_bytes(ColorSchemeChoice::Light),
                    baseline: baseline(2),
                },
            },
        ],
        vec![WriteStep::immediate(WriteReply::Refused(
            SettingsFileRefusal::StaleRoot,
        ))],
    );
    let _lease = fake.install(seed + 1);
    let mut app =
        start_root_app_with_port(&base, seed, Arc::new(GatedRootPort::new(root_gate.clone())))?;
    let _root_release = ReleaseOnDrop(root_gate.clone());
    let _settings_release = ReleaseOnDrop(settings_gate.clone());
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-dark")?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(root_gate.wait_entered(Duration::from_secs(5)));
    wait_status(&mut app, "root-invalid", ROOT_INVALID_TEXT)?;
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    assert!(!is_editable(&app, "id:settings-color-light")?);
    assert!(!present(&app, "id:settings-retry")?);
    root_gate.release();
    assert!(fake.wait_reads(2, Duration::from_secs(5)));
    assert!(settings_gate.wait_entered(Duration::from_secs(5)));
    wait_status(&mut app, "loading", LOADING_TEXT)?;
    assert!(!is_editable(&app, "id:settings-color-light")?);
    settings_gate.release();
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    assert!(is_editable(&app, "id:settings-color-light")?);
    assert_eq!(fake.write_count(), 1);
    Ok(())
}

#[test]
fn recheck_running_does_not_interrupt_loaded_settings() -> Result<(), String> {
    let base = fresh_base("healthy-recheck");
    prepare_existing_root(&base);
    let gate = Gate::new();
    let port = Arc::new(GatedRootPort::new(gate.clone()));
    let seed = next_generation_seed();
    let fake = FakeSettingsPort::new(vec![initial_system()], Vec::new());
    let _lease = fake.install(seed + 1);
    let mut app = start_root_app_with_port(&base, seed, port)?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-close")?;
    app.wait_for("id:page-home")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.wait_for("id:root-recheck")?;
    app.press("id:root-recheck")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    assert!(is_editable(&app, "id:settings-color-light")?);
    assert_eq!(fake.read_count(), 1);
    gate.release();
    app.wait(Duration::from_millis(80))?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    assert!(is_editable(&app, "id:settings-color-light")?);
    assert_eq!(fake.read_count(), 1);
    Ok(())
}

#[test]
fn inflight_unencodable_choice_never_writes_old_pending_or_reports_saved() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let bytes = near_limit_dark_doc();
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "inflight-unencodable",
        vec![ReadStep::immediate(ReadReply::Present {
            bytes,
            baseline: baseline(1),
        })],
        vec![
            WriteStep {
                gate: Some(gate.clone()),
                reply: WriteReply::Created(baseline(2)),
            },
            WriteStep::immediate(WriteReply::Created(baseline(3))),
        ],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    assert_eq!(background_color(&app), Some(0x171714ff));
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-color-system")?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    gate.release();
    app.wait(Duration::from_millis(80))?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert_eq!(fake.write_count(), 1);
    assert!(!present(&app, "id:settings-retry")?);
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-color-system"))?
            .expect("system")
            .checked,
        Some(nsh_core::Checked::True)
    );
    Ok(())
}
