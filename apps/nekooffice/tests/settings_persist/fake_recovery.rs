use super::*;
use std::time::Duration;

use crate::fake::{
    Gate, ReadReply, ReadStep, ReleaseOnDrop, WriteReply, WriteStep, baseline, document_bytes,
};
use nekooffice_platform::settings::{
    ColorSchemeChoice, SettingsDocument, SettingsFileRefusal, SettingsWriteBaseline,
};

#[test]
fn reconcile_candidate_continues_newer_pending_and_writes_latest_choice() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let second_gate = Gate::new();
    let _second_release = ReleaseOnDrop(second_gate.clone());
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "reconcile-follows-pending",
        vec![
            initial_system(),
            ReadStep::immediate(ReadReply::Present {
                bytes: document_bytes(ColorSchemeChoice::Light),
                baseline: baseline(2),
            }),
        ],
        vec![
            WriteStep {
                gate: Some(gate.clone()),
                reply: WriteReply::Unknown,
            },
            WriteStep {
                gate: Some(second_gate.clone()),
                reply: WriteReply::Created(baseline(3)),
            },
        ],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-color-dark")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert_eq!(background_color(&app), Some(0x171714ff));
    gate.release();
    assert!(fake.wait_writes(2, Duration::from_secs(5)));
    assert!(second_gate.wait_entered(Duration::from_secs(5)));
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    let writes = fake.writes();
    assert_eq!(writes.len(), 2);
    assert_eq!(
        writes[1].request.baseline,
        SettingsWriteBaseline::Existing(baseline(2))
    );
    let latest: serde_json::Value =
        serde_json::from_slice(writes[1].request.bytes.as_bytes()).expect("json");
    assert_eq!(latest["colorScheme"], "dark");
    second_gate.release();
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(fake.read_count(), 2);
    assert_eq!(fake.write_count(), 2);
    assert_eq!(background_color(&app), Some(0x171714ff));
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-color-dark"))?
            .expect("dark")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert!(!present(&app, "id:settings-retry")?);
    Ok(())
}

#[test]
fn reconcile_candidate_unencodable_pending_does_not_report_saved() -> Result<(), String> {
    let bytes = near_limit_dark_doc();
    let candidate = SettingsDocument::decode(&bytes)
        .expect("near limit")
        .with_color_scheme(ColorSchemeChoice::Light)
        .encode()
        .expect("light fits")
        .into_bytes();
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "reconcile-unencodable-pending",
        vec![
            ReadStep::immediate(ReadReply::Present {
                bytes,
                baseline: baseline(1),
            }),
            ReadStep::immediate(ReadReply::Present {
                bytes: candidate,
                baseline: baseline(2),
            }),
        ],
        vec![WriteStep {
            gate: Some(gate.clone()),
            reply: WriteReply::Unknown,
        }],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-color-system")?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert!(!present(&app, "id:settings-retry")?);
    gate.release();
    assert!(fake.wait_reads(2, Duration::from_secs(5)));
    app.wait(Duration::from_millis(80))?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert_eq!(fake.read_count(), 2);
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

#[test]
fn changed_refresh_encode_error_recovers_for_later_valid_selection() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let refresh_gate = Gate::new();
    let _refresh_release = ReleaseOnDrop(refresh_gate.clone());
    let bytes = near_limit_dark_doc();
    let refreshed = bytes.clone();
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "changed-refresh-encode-error",
        vec![
            ReadStep::immediate(ReadReply::Present {
                bytes,
                baseline: baseline(1),
            }),
            ReadStep {
                gate: Some(refresh_gate.clone()),
                reply: ReadReply::Present {
                    bytes: refreshed,
                    baseline: baseline(2),
                },
            },
        ],
        vec![
            WriteStep {
                gate: Some(gate.clone()),
                reply: WriteReply::Refused(SettingsFileRefusal::Changed),
            },
            WriteStep::immediate(WriteReply::Created(baseline(3))),
        ],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-color-system")?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    gate.release();
    assert!(fake.wait_reads(2, Duration::from_secs(5)));
    assert!(refresh_gate.wait_entered(Duration::from_secs(5)));
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert!(!present(&app, "id:settings-retry")?);
    refresh_gate.release();
    app.wait(Duration::from_millis(80))?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert!(!present(&app, "id:settings-retry")?);
    assert_eq!(fake.read_count(), 2);
    assert_eq!(fake.write_count(), 1);
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(fake.write_count(), 2);
    let writes = fake.writes();
    assert_eq!(
        writes[1].request.baseline,
        SettingsWriteBaseline::Existing(baseline(2))
    );
    let value: serde_json::Value =
        serde_json::from_slice(writes[1].request.bytes.as_bytes()).expect("json");
    assert_eq!(value["colorScheme"], "light");
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-color-light"))?
            .expect("light")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert!(!present(&app, "id:settings-retry")?);
    Ok(())
}

#[test]
fn retry_is_hidden_for_unencodable_pending_and_works_for_valid_pending() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let bytes = near_limit_dark_doc();
    let (mut hidden, _base, hidden_fake, _lease) = authorized_fake_app(
        "retry-hidden-unencodable",
        vec![ReadStep::immediate(ReadReply::Present {
            bytes: bytes.clone(),
            baseline: baseline(1),
        })],
        vec![WriteStep {
            gate: Some(gate.clone()),
            reply: WriteReply::Refused(SettingsFileRefusal::UnsafeTarget),
        }],
    )?;
    open_settings(&mut hidden)?;
    wait_status(&mut hidden, "loaded", LOADED_TEXT)?;
    hidden.press("id:settings-color-light")?;
    wait_status(&mut hidden, "saving", SAVING_TEXT)?;
    assert!(hidden_fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    hidden.press("id:settings-color-system")?;
    wait_status(&mut hidden, "failed", FAILED_TEXT)?;
    assert!(!present(&hidden, "id:settings-retry")?);
    gate.release();
    hidden.wait(Duration::from_millis(80))?;
    wait_status(&mut hidden, "failed", FAILED_TEXT)?;
    assert!(!present(&hidden, "id:settings-retry")?);
    assert_eq!(hidden_fake.write_count(), 1);
    assert_eq!(background_color(&hidden), Some(0xfbfaf6ff));
    assert_eq!(
        hidden
            .screen()
            .accessibility(Some("id:settings-color-system"))?
            .expect("system")
            .checked,
        Some(nsh_core::Checked::True)
    );

    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let (mut valid, _base, valid_fake, _lease) = authorized_fake_app(
        "retry-visible-valid",
        vec![ReadStep::immediate(ReadReply::Present {
            bytes,
            baseline: baseline(1),
        })],
        vec![
            WriteStep {
                gate: Some(gate.clone()),
                reply: WriteReply::Refused(SettingsFileRefusal::UnsafeTarget),
            },
            WriteStep::immediate(WriteReply::Created(baseline(2))),
        ],
    )?;
    open_settings(&mut valid)?;
    wait_status(&mut valid, "loaded", LOADED_TEXT)?;
    valid.press("id:settings-color-light")?;
    wait_status(&mut valid, "saving", SAVING_TEXT)?;
    assert!(valid_fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    gate.release();
    wait_status(&mut valid, "failed", FAILED_TEXT)?;
    assert!(present(&valid, "id:settings-retry")?);
    valid.press("id:settings-retry")?;
    wait_status(&mut valid, "saved", SAVED_TEXT)?;
    assert_eq!(valid_fake.write_count(), 2);
    let writes = valid_fake.writes();
    assert_eq!(
        writes[1].request.baseline,
        SettingsWriteBaseline::Existing(baseline(1))
    );
    let value: serde_json::Value =
        serde_json::from_slice(writes[1].request.bytes.as_bytes()).expect("json");
    assert_eq!(value["colorScheme"], "light");
    assert_eq!(background_color(&valid), Some(0xfbfaf6ff));
    assert!(!present(&valid, "id:settings-retry")?);
    Ok(())
}
