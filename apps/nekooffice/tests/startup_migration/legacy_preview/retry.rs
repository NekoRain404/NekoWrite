use super::super::*;
use super::support::*;
use super::{wait_absent, wait_present};

#[test]
fn consecutive_retries_succeed_with_the_same_check_snapshot_and_request() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![
        Step::Immediate(Reply::Listing(listing(vec![regular(b"a", 1)], None))),
        Step::Immediate(Reply::Listing(listing(vec![regular(b"b", 2)], None))),
        Step::Immediate(Reply::Listing(listing(vec![regular(b"c", 3)], None))),
    ]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    let name_0 = "id:legacy-preview-entry-name-0";
    wait_text(&mut app, name_0, "a")?;
    assert!(app.screen().matches(PREVIEW_RETRY)?);

    app.press(PREVIEW_RETRY)?;
    wait_text(&mut app, name_0, "b")?;
    assert!(app.screen().matches(PREVIEW_RETRY)?);
    app.press(PREVIEW_RETRY)?;
    wait_text(&mut app, name_0, "c")?;
    assert!(app.screen().matches(PREVIEW_RETRY)?);

    assert_eq!(port.calls(), 3);
    assert_eq!(
        port.request_roots(),
        vec![
            LEGACY_ROOT_RAW.as_bytes().to_vec(),
            LEGACY_ROOT_RAW.as_bytes().to_vec(),
            LEGACY_ROOT_RAW.as_bytes().to_vec(),
        ],
        "every retry re-lists the same captured legacy root"
    );
    assert_eq!(probe.calls(), 3, "preview retries never rerun the check");
    assert_eq!(
        view_text(&app, PREVIEW_COUNT),
        "Top-level entries listed: 1"
    );
    assert!(app.screen().matches(PREVIEW_PANEL)?);
    Ok(())
}

#[test]
fn running_close_discards_late_success_and_keeps_the_lease_until_worker_returns()
-> Result<(), String> {
    let gate = CallGate::new();
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeRootInventoryPort::new(vec![
        Step::Blocked {
            gate: gate.clone(),
            reply: Reply::Listing(listing(vec![directory(b"late-secret")], None)),
        },
        Step::Immediate(Reply::Listing(listing(Vec::new(), None))),
    ]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert_eq!(view_text(&app, PREVIEW_RUNNING_NOTE), RUNNING_NOTE_TEXT);

    app.press(PREVIEW_CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    assert!(!app.screen().matches("id:data-location-panel")?);

    // The read already in progress was not interrupted: reopening the check
    // fails busy while the old worker still holds the shared lease.
    open_panel(&mut app)?;
    wait_busy_rows(&mut app)?;
    assert_eq!(probe.calls(), 3, "busy launch must not start a probe");
    assert_eq!(port.calls(), 1);

    gate.release();
    retry_until_probe_call(&mut app, &probe, 4)?;
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, "nekooffice.migration", "absent")?;
    wait_summary(&mut app, LEGACY_MIGRATION_SUMMARY)?;
    wait_present(&mut app, PREVIEW_ACTION)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    wait_until(
        &mut app,
        |app| view_text(app, PREVIEW_COUNT) == "Top-level entries listed: 0",
        "fresh preview after lease release",
    )?;
    assert_eq!(port.calls(), 2);
    assert_eq!(probe.calls(), 6);
    assert_history_never_contains(&seen, "late-secret");
    Ok(())
}

#[test]
fn result_cancel_and_close_invalidate_snapshot_and_require_a_fresh_check() -> Result<(), String> {
    for control in [PREVIEW_CANCEL, PREVIEW_CLOSE] {
        let mut script = legacy_script();
        script.extend(legacy_script());
        let probe = Arc::new(ScriptedProbe::new(script));
        let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
            vec![regular(b"done", 4)],
            None,
        )))]);
        let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_legacy_check(&mut app)?;
        app.press(PREVIEW_ACTION)?;
        wait_text(&mut app, "id:legacy-preview-entry-name-0", "done")?;
        app.press(control)?;
        app.wait_for("id:page-home")?;
        assert!(!app.screen().matches(PREVIEW_PANEL)?);
        assert!(!app.screen().matches(PREVIEW_RETRY)?);

        open_panel(&mut app)?;
        assert!(!app.screen().matches(PREVIEW_PANEL)?);
        wait_status(&mut app, "nekooffice", "absent")?;
        wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
        wait_summary(&mut app, LEGACY_MIGRATION_SUMMARY)?;
        wait_present(&mut app, PREVIEW_ACTION)?;
        assert!(
            !app.screen().matches(PREVIEW_PANEL)?,
            "{control}: old preview result must stay invalidated"
        );
        assert_eq!(probe.calls(), 6, "{control}: reopening runs a fresh check");
        assert_eq!(port.calls(), 1, "{control}: preview is not re-run");
    }
    Ok(())
}

#[test]
fn navigation_from_running_and_result_invalidates_preview_and_late_success() -> Result<(), String> {
    let gate = CallGate::new();
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeRootInventoryPort::new(vec![
        Step::Blocked {
            gate: gate.clone(),
            reply: Reply::Listing(listing(vec![directory(b"late-nav")], None)),
        },
        Step::Immediate(Reply::Listing(listing(Vec::new(), None))),
    ]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    assert!(!app.screen().matches("id:data-location-panel")?);
    gate.release();
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_legacy_check_after_release(&mut app)?;
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    assert!(!app.screen().matches("id:legacy-preview-entry-name-0")?);
    assert_history_never_contains(&seen, "late-nav");
    assert_eq!(port.calls(), 1);
    Ok(())
}

#[test]
fn check_retry_and_close_invalidate_old_snapshot_and_keep_creation_working() -> Result<(), String> {
    let mut script = legacy_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press("id:data-location-retry")?;
    wait_absent(&mut app, PREVIEW_ACTION)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    wait_present(&mut app, "id:create-empty-root")?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.calls(), 0);
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);

    // A fresh legacy-only check after closing again offers preview.
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    assert_eq!(probe.calls(), 6, "reopen runs a fresh check");
    assert_eq!(port.calls(), 0);
    Ok(())
}

#[test]
fn late_failure_and_late_panic_after_close_are_discarded_and_lease_recovers() -> Result<(), String>
{
    for (name, reply, forbidden) in [
        (
            "late failure",
            Reply::Failure(nekooffice_migration::RootInventoryFailure::PermissionDenied),
            "permission denied",
        ),
        ("late panic", Reply::Panic, "worker stopped"),
    ] {
        let gate = CallGate::new();
        let mut script = legacy_script();
        script.extend(legacy_script());
        let probe = Arc::new(ScriptedProbe::new(script));
        let port = FakeRootInventoryPort::new(vec![
            Step::Blocked {
                gate: gate.clone(),
                reply,
            },
            Step::Immediate(Reply::Listing(listing(Vec::new(), None))),
        ]);
        let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
        let _release = ReleaseOnDrop(gate.clone());
        let seen = observe_texts(&mut app);
        app.wait_for("id:page-home")?;
        open_legacy_check(&mut app)?;
        app.press(PREVIEW_ACTION)?;
        wait_present(&mut app, PREVIEW_PANEL)?;
        assert!(gate.wait_entered(Duration::from_secs(5)));
        app.press(PREVIEW_CLOSE)?;
        app.wait_for("id:page-home")?;
        assert!(!app.screen().matches(PREVIEW_PANEL)?);
        gate.release();

        open_legacy_check_after_release(&mut app)?;
        assert_history_never_contains(&seen, forbidden);
        app.press(PREVIEW_ACTION)?;
        wait_present(&mut app, PREVIEW_PANEL)?;
        wait_until(
            &mut app,
            |app| view_text(app, PREVIEW_COUNT) == "Top-level entries listed: 0",
            &format!("{name}: lease recovers"),
        )?;
        assert_eq!(port.calls(), 2);
    }
    Ok(())
}

#[test]
fn epoch_and_generation_exhaustion_after_preview_fails_closed_and_hides_action()
-> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
        Vec::new(),
        None,
    )))]);
    let props = props_with_generation_and_port(valid_plan(), &probe, u64::MAX - 1, &port);
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    wait_text(&mut app, PREVIEW_COUNT, "Top-level entries listed: 0")?;
    assert_eq!(port.calls(), 1);

    // Closing invalidates with epoch at u64::MAX: checked_add fails closed,
    // sets epoch overflow and clears the preview result/surface.
    app.press(PREVIEW_CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_failed_rows(&mut app, OVERFLOW_DETAIL)?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    assert_eq!(probe.calls(), 3, "exhausted epoch never launches a probe");
    assert_eq!(port.calls(), 1, "exhausted state never calls preview port");
    Ok(())
}

#[test]
fn duplicate_click_launches_only_one_port_call() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Blocked {
        gate: gate.clone(),
        reply: Reply::Listing(listing(Vec::new(), None)),
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    let _ = app.press(PREVIEW_ACTION);
    app.settle();
    assert_eq!(
        port.calls(),
        1,
        "duplicate click must not start another worker"
    );
    gate.release();
    wait_text(&mut app, PREVIEW_COUNT, "Top-level entries listed: 0")?;
    assert_eq!(port.calls(), 1);
    assert_eq!(probe.calls(), 3);
    Ok(())
}
