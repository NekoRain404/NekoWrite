use super::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::fake::{
    Gate, ReadReply, ReadStep, ReleaseOnDrop, WriteReply, WriteStep, baseline, document_bytes,
};
use nekooffice_platform::settings::{
    ColorSchemeChoice, SettingsDocument, SettingsFileRefusal, SettingsWriteBaseline,
};

fn is_editable(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().enabled(selector)
}

#[test]
fn read_refusals_map_to_exact_read_only_states_and_keep_system() -> Result<(), String> {
    let cases: [(ReadReply, &str, &str); 6] = [
        (
            ReadReply::Refused(SettingsFileRefusal::Unsupported),
            "unsupported",
            UNSUPPORTED_TEXT,
        ),
        (
            ReadReply::Refused(SettingsFileRefusal::UnsafeTarget),
            "unreadable",
            UNREADABLE_TEXT,
        ),
        (
            ReadReply::Refused(SettingsFileRefusal::TooLarge),
            "unreadable",
            UNREADABLE_TEXT,
        ),
        (
            ReadReply::Refused(SettingsFileRefusal::Changed),
            "unreadable",
            UNREADABLE_TEXT,
        ),
        (
            ReadReply::Refused(SettingsFileRefusal::Cancelled),
            "unreadable",
            UNREADABLE_TEXT,
        ),
        (ReadReply::Indeterminate, "unreadable", UNREADABLE_TEXT),
    ];
    for (index, (reply, kind, copy)) in cases.into_iter().enumerate() {
        let (mut app, _base, _fake, _lease) = authorized_fake_app(
            &format!("read-refusal-{index}"),
            vec![ReadStep::immediate(reply)],
            Vec::new(),
        )?;
        open_settings(&mut app)?;
        wait_status(&mut app, kind, copy)?;
        assert_eq!(background_color(&app), Some(0xfbfaf6ff));
        for selector in [
            "id:settings-color-system",
            "id:settings-color-light",
            "id:settings-color-dark",
        ] {
            assert!(!app.screen().enabled(selector)?, "{selector}");
        }
        assert_eq!(
            app.screen()
                .accessibility(Some("id:settings-color-system"))?
                .expect("system")
                .checked,
            Some(nsh_core::Checked::True)
        );
        assert!(!present(&app, "id:settings-retry")?);
    }
    Ok(())
}

#[test]
fn read_stale_and_unsafe_root_have_distinct_states() -> Result<(), String> {
    let base = fresh_base("read-stale");
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let root_gate = Gate::new();
    let fake = FakeSettingsPort::new(
        vec![
            ReadStep::immediate(ReadReply::Refused(SettingsFileRefusal::StaleRoot)),
            initial_system(),
        ],
        Vec::new(),
    );
    let _lease = fake.install(seed + 1);
    let mut stale =
        start_root_app_with_port(&base, seed, Arc::new(GatedRootPort::new(root_gate.clone())))?;
    let _root_release = ReleaseOnDrop(root_gate.clone());
    authorize_existing_root(&mut stale)?;
    open_settings(&mut stale)?;
    assert!(root_gate.wait_entered(Duration::from_secs(5)));
    wait_status(&mut stale, "root-invalid", ROOT_INVALID_TEXT)?;
    assert!(!is_editable(&stale, "id:settings-color-light")?);
    root_gate.release();
    wait_status(&mut stale, "loaded", LOADED_TEXT)?;
    assert!(is_editable(&stale, "id:settings-color-light")?);
    assert_eq!(fake.read_count(), 2);

    let base = fresh_base("read-unsafe-root");
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let fake = FakeSettingsPort::new(
        vec![ReadStep::immediate(ReadReply::Refused(
            SettingsFileRefusal::UnsafeRoot,
        ))],
        Vec::new(),
    );
    let _lease = fake.install(seed + 1);
    let mut app = start_root_app(&base, seed)?;
    app.wait_for("id:page-home")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.wait_for("id:verify-verified-root")?;
    app.press("id:verify-verified-root")?;
    app.wait_for("id:verified-root-confirm-panel")?;
    app.press("id:verified-root-confirm")?;
    wait_until(
        &mut app,
        |app| {
            app.screen()
                .matches("id:root-invalid-status")
                .unwrap_or(false)
        },
        "root-unsafe callback invalidates root UI",
    )?;
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    open_settings(&mut app)?;
    wait_status(&mut app, "root-unsafe", ROOT_UNSAFE_TEXT)?;
    assert!(!is_editable(&app, "id:settings-color-light")?);
    Ok(())
}

#[test]
fn write_refusals_map_exact_and_retry_visibility_matches_queue() -> Result<(), String> {
    let retryable = [
        SettingsFileRefusal::UnsafeTarget,
        SettingsFileRefusal::TooLarge,
        SettingsFileRefusal::Cancelled,
        SettingsFileRefusal::Unavailable,
        SettingsFileRefusal::Unsupported,
    ];
    for (index, refusal) in retryable.into_iter().enumerate() {
        let (mut app, _base, fake, _lease) = authorized_fake_app(
            &format!("write-refusal-{index}"),
            vec![initial_system()],
            vec![WriteStep::immediate(WriteReply::Refused(refusal))],
        )?;
        open_settings(&mut app)?;
        wait_status(&mut app, "loaded", LOADED_TEXT)?;
        app.press("id:settings-color-light")?;
        wait_status(&mut app, "failed", FAILED_TEXT)?;
        assert_eq!(background_color(&app), Some(0xfbfaf6ff));
        assert_eq!(fake.write_count(), 1);
        assert!(present(&app, "id:settings-retry")?);
        assert!(is_editable(&app, "id:settings-color-dark")?);
    }
    Ok(())
}

#[test]
fn unknown_write_reconciles_candidate_old_and_unresolved_without_auto_retry() -> Result<(), String>
{
    // candidate == the planned document and baseline is new: saved.
    let candidate_doc = SettingsDocument::default().with_color_scheme(ColorSchemeChoice::Light);
    let candidate_bytes = candidate_doc.encode().expect("encode").into_bytes();
    let (mut candidate, _base, fake, _lease) = authorized_fake_app(
        "unknown-candidate",
        vec![
            initial_system(),
            ReadStep::immediate(ReadReply::Present {
                bytes: candidate_bytes,
                baseline: baseline(5),
            }),
        ],
        vec![WriteStep::immediate(WriteReply::Unknown)],
    )?;
    open_settings(&mut candidate)?;
    wait_status(&mut candidate, "loaded", LOADED_TEXT)?;
    candidate.press("id:settings-color-light")?;
    wait_status(&mut candidate, "saved", SAVED_TEXT)?;
    assert_eq!(fake.write_count(), 1);

    // read still has the old baseline: failed, no automatic second write.
    let old_bytes = document_bytes(ColorSchemeChoice::System);
    let old_baseline = baseline(1);
    let (mut old, _base, fake_old, _lease) = authorized_fake_app(
        "unknown-old",
        vec![
            ReadStep::immediate(ReadReply::Present {
                bytes: old_bytes.clone(),
                baseline: old_baseline.clone(),
            }),
            ReadStep::immediate(ReadReply::Present {
                bytes: old_bytes,
                baseline: old_baseline,
            }),
        ],
        vec![WriteStep::immediate(WriteReply::Unknown)],
    )?;
    open_settings(&mut old)?;
    wait_status(&mut old, "loaded", LOADED_TEXT)?;
    old.press("id:settings-color-light")?;
    wait_status(&mut old, "failed", FAILED_TEXT)?;
    assert_eq!(fake_old.write_count(), 1);

    // neither candidate nor old baseline: uncertain, read-only, no write again.
    let (mut unresolved, _base, fake_unresolved, _lease) = authorized_fake_app(
        "unknown-unresolved",
        vec![
            initial_system(),
            ReadStep::immediate(ReadReply::Present {
                bytes: document_bytes(ColorSchemeChoice::Dark),
                baseline: baseline(9),
            }),
        ],
        vec![WriteStep::immediate(WriteReply::Unknown)],
    )?;
    open_settings(&mut unresolved)?;
    wait_status(&mut unresolved, "loaded", LOADED_TEXT)?;
    unresolved.press("id:settings-color-light")?;
    wait_status(&mut unresolved, "uncertain", UNCERTAIN_TEXT)?;
    assert_eq!(fake_unresolved.write_count(), 1);
    assert!(!is_editable(&unresolved, "id:settings-color-light")?);
    assert!(!present(&unresolved, "id:settings-retry")?);
    assert_eq!(background_color(&unresolved), Some(0xfbfaf6ff));
    Ok(())
}

#[test]
fn changed_write_refreshes_baseline_and_replans_latest_pending() -> Result<(), String> {
    let refreshed_bytes = br#"{"schema":1,"colorScheme":"system","preserved":7}"#.to_vec();
    let refreshed_baseline = baseline(2);
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "changed-refresh",
        vec![
            initial_system(),
            ReadStep::immediate(ReadReply::Present {
                bytes: refreshed_bytes,
                baseline: refreshed_baseline.clone(),
            }),
        ],
        vec![
            WriteStep::immediate(WriteReply::Refused(SettingsFileRefusal::Changed)),
            WriteStep::immediate(WriteReply::Created(baseline(3))),
        ],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(fake.write_count(), 2);
    let writes = fake.writes();
    assert_eq!(
        writes[1].request.baseline,
        SettingsWriteBaseline::Existing(refreshed_baseline)
    );
    let value: serde_json::Value =
        serde_json::from_slice(writes[1].request.bytes.as_bytes()).expect("json");
    assert_eq!(value["colorScheme"], "light");
    assert_eq!(value["preserved"], 7);
    Ok(())
}

#[test]
fn select_while_baseline_untrusted_reports_baseline_stale_and_keeps_latest() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let refreshed_baseline = baseline(2);
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "baseline-stale",
        vec![
            initial_system(),
            ReadStep {
                gate: Some(gate.clone()),
                reply: ReadReply::Present {
                    bytes: document_bytes(ColorSchemeChoice::System),
                    baseline: refreshed_baseline,
                },
            },
        ],
        vec![
            WriteStep::immediate(WriteReply::Refused(SettingsFileRefusal::Changed)),
            WriteStep::immediate(WriteReply::Created(baseline(3))),
        ],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-color-dark")?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert_eq!(background_color(&app), Some(0x171714ff));
    assert!(!present(&app, "id:settings-retry")?);
    gate.release();
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(fake.write_count(), 2);
    let value: serde_json::Value =
        serde_json::from_slice(fake.writes()[1].request.bytes.as_bytes()).expect("json");
    assert_eq!(value["colorScheme"], "dark");
    Ok(())
}

#[test]
fn rapid_selection_coalesces_latest_pending_and_encode_error_does_not_write() -> Result<(), String>
{
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "rapid-coalesce",
        vec![initial_system()],
        vec![
            WriteStep {
                gate: Some(gate.clone()),
                reply: WriteReply::Created(baseline(2)),
            },
            WriteStep::immediate(WriteReply::Replaced(baseline(3))),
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
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(fake.write_count(), 2);
    let second: serde_json::Value =
        serde_json::from_slice(fake.writes()[1].request.bytes.as_bytes()).expect("json");
    assert_eq!(second["colorScheme"], "dark");

    let mut exact = br#"{"schema":1,"x":""#.to_vec();
    let suffix = br#""}"#;
    exact.extend(std::iter::repeat_n(
        b'a',
        65_536 - exact.len() - suffix.len(),
    ));
    exact.extend_from_slice(suffix);
    assert_eq!(exact.len(), 65_536);
    let (mut huge, _base, huge_fake, _lease) = authorized_fake_app(
        "encode-error",
        vec![ReadStep::immediate(ReadReply::Present {
            bytes: exact,
            baseline: baseline(1),
        })],
        Vec::new(),
    )?;
    open_settings(&mut huge)?;
    wait_status(&mut huge, "loaded", LOADED_TEXT)?;
    huge.press("id:settings-color-light")?;
    wait_status(&mut huge, "failed", FAILED_TEXT)?;
    assert_eq!(huge_fake.write_count(), 0);
    assert_eq!(background_color(&huge), Some(0xfbfaf6ff));
    assert!(!present(&huge, "id:settings-retry")?);
    Ok(())
}

#[test]
fn refused_write_keeps_newer_pending_for_manual_retry() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "refusal-latest-pending",
        vec![initial_system()],
        vec![
            WriteStep {
                gate: Some(gate.clone()),
                reply: WriteReply::Refused(SettingsFileRefusal::UnsafeTarget),
            },
            WriteStep::immediate(WriteReply::Created(baseline(2))),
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
    gate.release();
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert!(present(&app, "id:settings-retry")?);
    assert_eq!(background_color(&app), Some(0x171714ff));
    app.press("id:settings-retry")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(fake.write_count(), 2);
    let value: serde_json::Value =
        serde_json::from_slice(fake.writes()[1].request.bytes.as_bytes()).expect("json");
    assert_eq!(value["colorScheme"], "dark");
    Ok(())
}

#[test]
fn loading_is_read_only_and_window_close_prompt_cancel_keeps_inflight_write() -> Result<(), String>
{
    let read_gate = Gate::new();
    let _read_release = ReleaseOnDrop(read_gate.clone());
    let (mut loading, _base, fake, _lease) = authorized_fake_app(
        "loading-state",
        vec![ReadStep {
            gate: Some(read_gate.clone()),
            reply: initial_system().reply,
        }],
        Vec::new(),
    )?;
    assert!(fake.wait_reads(1, Duration::from_secs(5)));
    assert_eq!(fake.read_count(), 1);
    assert!(read_gate.wait_entered(Duration::from_secs(5)));
    open_settings(&mut loading)?;
    wait_status(&mut loading, "loading", LOADING_TEXT)?;
    assert!(!is_editable(&loading, "id:settings-color-light")?);
    read_gate.release();
    wait_status(&mut loading, "loaded", LOADED_TEXT)?;

    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "close-cancel-keeps",
        vec![initial_system()],
        vec![WriteStep {
            gate: Some(gate.clone()),
            reply: WriteReply::Created(baseline(2)),
        }],
    )?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    go_home(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-dark")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-close")?;
    app.wait_for("id:page-home")?;
    open_settings(&mut app)?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(!fake.writes()[0].cancel.is_cancelled());
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(!fake.writes()[0].cancel.is_cancelled());
    gate.release();
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(background_color(&app), Some(0x171714ff));

    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let (mut closing, _base, fake, _lease) = authorized_fake_app(
        "close-no-saved",
        vec![initial_system()],
        vec![WriteStep {
            gate: Some(gate.clone()),
            reply: WriteReply::Created(baseline(2)),
        }],
    )?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    closing.observe(move |_step, batch| {
        for item in &batch.items {
            if let nsh_core::MountItem::Text { text, .. } = item {
                sink.lock().expect("seen").push(text.text.to_string());
            }
        }
    });
    open_settings(&mut closing)?;
    wait_status(&mut closing, "loaded", LOADED_TEXT)?;
    closing.press("id:settings-color-dark")?;
    wait_status(&mut closing, "saving", SAVING_TEXT)?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    closing.press_window_close("main")?;
    wait_until(
        &mut closing,
        |app| app.screen().matches("id:bootstrap-root").is_ok_and(|m| !m),
        "window closed",
    )?;
    gate.release();
    closing.wait(Duration::from_millis(80))?;
    let seen = seen.lock().expect("seen");
    assert!(!seen.iter().any(|text| text.contains(SAVED_TEXT)));
    Ok(())
}

#[test]
fn changed_queued_present_applies_refreshed_choice_as_loaded() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let refreshed = document_bytes(ColorSchemeChoice::Light);
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "changed-queued-present",
        vec![
            ReadStep::immediate(ReadReply::Absent),
            ReadStep {
                gate: Some(gate.clone()),
                reply: ReadReply::Present {
                    bytes: refreshed,
                    baseline: baseline(2),
                },
            },
        ],
        vec![WriteStep::immediate(WriteReply::Refused(
            SettingsFileRefusal::Changed,
        ))],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "default", DEFAULT_TEXT)?;
    app.press("id:settings-color-light")?;
    assert!(fake.wait_reads(2, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    gate.release();
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-color-light"))?
            .expect("light")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert!(!present(&app, "id:settings-retry")?);
    assert_eq!(fake.read_count(), 2);
    assert_eq!(fake.write_count(), 1);
    Ok(())
}

#[test]
fn changed_queued_absent_system_defaults_without_failed() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let (mut app, _base, fake, _lease) = authorized_fake_app(
        "changed-queued-absent",
        vec![initial_system(), ReadStep::immediate(ReadReply::Absent)],
        vec![WriteStep {
            gate: Some(gate.clone()),
            reply: WriteReply::Refused(SettingsFileRefusal::Changed),
        }],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-color-system")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    gate.release();
    wait_status(&mut app, "default", DEFAULT_TEXT)?;
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-color-system"))?
            .expect("system")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert!(!present(&app, "id:settings-retry")?);
    assert_eq!(fake.read_count(), 2);
    assert_eq!(fake.write_count(), 1);
    Ok(())
}

#[test]
fn unknown_reconcile_unconfirmable_results_stay_uncertain_not_read_only() -> Result<(), String> {
    let replies = [
        ReadReply::Present {
            bytes: b"{not-json".to_vec(),
            baseline: baseline(7),
        },
        ReadReply::Present {
            bytes: br#"{"schema":2}"#.to_vec(),
            baseline: baseline(8),
        },
        ReadReply::Indeterminate,
        ReadReply::Refused(SettingsFileRefusal::Changed),
        ReadReply::Refused(SettingsFileRefusal::UnsafeTarget),
    ];
    for (index, reply) in replies.into_iter().enumerate() {
        let (mut app, _base, fake, _lease) = authorized_fake_app(
            &format!("unknown-unresolved-{index}"),
            vec![initial_system(), ReadStep::immediate(reply)],
            vec![WriteStep::immediate(WriteReply::Unknown)],
        )?;
        open_settings(&mut app)?;
        wait_status(&mut app, "loaded", LOADED_TEXT)?;
        app.press("id:settings-color-dark")?;
        assert!(fake.wait_reads(2, Duration::from_secs(5)));
        app.wait(Duration::from_millis(60))?;
        wait_status(&mut app, "uncertain", UNCERTAIN_TEXT)?;
        assert_eq!(background_color(&app), Some(0x171714ff));
        assert!(!is_editable(&app, "id:settings-color-light")?);
        assert!(!present(&app, "id:settings-retry")?);
        assert_eq!(fake.write_count(), 1);
    }
    Ok(())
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
