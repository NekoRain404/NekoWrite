use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_migration::migration_intent::MarkerSlotFailure;

#[test]
fn running_surface_has_only_close_and_close_discards_late_success() -> Result<(), String> {
    let plan = current_plan();
    let record = record_bytes_for(&plan);
    let gate = CallGate::new();
    let mut probe_script = marker_present_script();
    probe_script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let port = FakeSlot::new(vec![InspectStep::Blocked {
        gate: gate.clone(),
        outcome: present_bytes(record),
    }]);
    let mut app = start_headless(props(plan, &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert_eq!(view_text(&app, RUNNING_MESSAGE), RUNNING_MESSAGE_TEXT);
    assert_eq!(view_text(&app, RUNNING_NOTE), RUNNING_NOTE_TEXT);
    assert_eq!(view_text(&app, TITLE), TITLE_TEXT);
    assert_eq!(view_text(&app, NOTE), NOTE_TEXT);
    assert_eq!(
        view_text(&app, CURRENT_SOURCE_LABEL),
        CURRENT_SOURCE_LABEL_TEXT
    );
    assert_eq!(
        view_text(&app, CURRENT_SOURCE),
        "/tmp/nko-reconciliation-app-xdg/dev.nekowite.app"
    );
    assert_eq!(
        view_text(&app, CURRENT_TARGET_LABEL),
        CURRENT_TARGET_LABEL_TEXT
    );
    assert_eq!(
        view_text(&app, CURRENT_TARGET),
        "/tmp/nko-reconciliation-app-xdg/nekooffice"
    );
    assert_eq!(view_text(&app, MARKER_LABEL), MARKER_LABEL_TEXT);
    assert_eq!(
        view_text(&app, MARKER_PATH),
        "/tmp/nko-reconciliation-app-xdg/nekooffice.migration"
    );
    assert_eq!(view_text(&app, RUNNING_CLOSE), CLOSE_TEXT);
    assert!(!app.screen().matches(STATUS)?);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert!(!app.screen().matches(RECHECK)?);
    assert!(!app.screen().matches(CLOSE)?);
    assert!(!app.screen().matches("id:reconciliation-running-cancel")?);
    assert!(!app.screen().matches("id:reconciliation-retry")?);
    assert!(port.wait_inspect_calls(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));

    app.press(RUNNING_CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(PANEL)?);
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    gate.release();
    app.settle();
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert_history_never_contains(&seen, MATCHES_CURRENT_TEXT);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 1);

    reopen_after_release(&mut app)?;
    assert_eq!(probe.calls(), 6, "closing releases the lease");
    assert_eq!(port.inspect_count(), 1);
    Ok(())
}

#[test]
fn navigation_while_running_discards_late_failure_and_releases_lease() -> Result<(), String> {
    let gate = CallGate::new();
    let mut probe_script = marker_present_script();
    probe_script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let port = FakeSlot::new(vec![InspectStep::Blocked {
        gate: gate.clone(),
        outcome: failed_outcome(MarkerSlotFailure::PermissionDenied),
    }]);
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(PANEL)?);
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    gate.release();
    app.settle();
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert_history_never_contains(&seen, SLOT_PERMISSION_DENIED_TEXT);
    reopen_after_release(&mut app)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.inspect_count(), 1);
    assert_eq!(port.bind_count(), 0);
    Ok(())
}

#[test]
fn late_panic_after_close_is_discarded_and_lease_recovers() -> Result<(), String> {
    let gate = CallGate::new();
    let mut probe_script = marker_present_script();
    probe_script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let port = FakeSlot::new(vec![InspectStep::BlockedPanic { gate: gate.clone() }]);
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press(RUNNING_CLOSE)?;
    app.wait_for("id:page-home")?;
    gate.release();
    app.settle();
    assert_history_never_contains(&seen, WORKER_FAILED_TEXT);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    reopen_after_release(&mut app)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.inspect_count(), 1);
    Ok(())
}

#[test]
fn ticket_exhaustion_fails_closed_with_zero_inspect_and_releases_lease() -> Result<(), String> {
    let mut probe_script = marker_present_script();
    probe_script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props_seed(current_plan(), &probe, &port, u64::MAX))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_outcome(&mut app, TICKET_EXHAUSTED_TEXT)?;
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    assert_no_record_fields(&app)?;
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    app.press(RECHECK)?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, "nekooffice.migration", "present-unverified")?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    wait_present(&mut app, ACTION)?;
    assert_eq!(probe.calls(), 6, "lease returned after ticket failure");
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn epoch_exhaustion_at_max_minus_one_fails_closed_with_zero_inspect() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeSlot::new(Vec::new());
    let props = AppProps::with_initial_generation(current_plan(), probe_arc(&probe), u64::MAX - 1)
        .with_marker_slot(port.clone());
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_outcome(&mut app, EPOCH_EXHAUSTED_TEXT)?;
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    assert_no_record_fields(&app)?;
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    app.press(RECHECK)?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_failed_rows(&mut app, OVERFLOW_DETAIL)?;
    assert!(!app.screen().matches(ACTION)?);
    assert_eq!(probe.calls(), 3, "epoch overflow never launches a probe");
    assert_eq!(port.inspect_count(), 0);
    assert_eq!(port.bind_count(), 0);
    Ok(())
}

#[test]
fn recheck_after_success_clears_state_advances_epoch_and_redisplays_action() -> Result<(), String> {
    let plan = current_plan();
    let record = record_bytes_for(&plan);
    let mut probe_script = marker_present_script();
    probe_script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let port = FakeSlot::new(vec![
        InspectStep::Result(present_bytes(record.clone())),
        InspectStep::Result(present_bytes(record)),
    ]);
    let mut app = start_headless(props(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    assert_eq!(view_text(&app, RECHECK), RECHECK_TEXT);
    app.press(RECHECK)?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, "nekooffice.migration", "present-unverified")?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    wait_present(&mut app, ACTION)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.inspect_count(), 1);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    app.press(ACTION)?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    assert_eq!(port.inspect_count(), 2);
    assert_eq!(port.bind_count(), 0);
    Ok(())
}

#[test]
fn outcome_close_returns_home_and_reopen_runs_fresh_check() -> Result<(), String> {
    let plan = current_plan();
    let record = record_bytes_for(&plan);
    let mut probe_script = marker_present_script();
    probe_script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let port = FakeSlot::new(vec![InspectStep::Result(present_bytes(record))]);
    let mut app = start_headless(props(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    app.press(CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(PANEL)?);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    open_review_ready(&mut app)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.inspect_count(), 1);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    Ok(())
}
