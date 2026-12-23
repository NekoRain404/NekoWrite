use super::*;

#[test]
fn close_invalidates_ticket_and_reopen_fails_while_old_slow_worker_holds_slot() -> Result<(), String>
{
    let gate = CallGate::new();
    let retry_gate = CallGate::new();
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Absent,
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Blocked {
            gate: retry_gate.clone(),
            outcome: Outcome::Present,
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    let _release = ReleaseOnDrop(gate.clone());
    let _retry_release = ReleaseOnDrop(retry_gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(
        gate.wait_entered(Duration::from_secs(5)),
        "first probe started"
    );
    wait_summary(&mut app, CHECKING_SUMMARY)?;

    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);

    // Closing returns without waiting for the old blocking worker. Reopening
    // must fail fast instead of submitting another blocking task.
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_busy_rows(&mut app)?;
    assert_eq!(
        probe.calls(),
        1,
        "stale slow worker must occupy the only in-flight slot"
    );

    gate.release();
    wait_gated_worker_pending(
        &mut app,
        &probe,
        &retry_gate,
        4,
        &seen,
        CHECKED_ABSENT_SUMMARY,
    )?;
    retry_gate.release();
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_status(&mut app, "dev.nekowite.app", "absent")?;
    wait_status(&mut app, MARKER_ID, "absent")?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    assert_eq!(probe.calls(), 6);
    assert_history_never_contains(&seen, CHECKED_ABSENT_SUMMARY);
    Ok(())
}

#[test]
fn cancel_invalidates_ticket_and_reopen_fails_while_old_slow_worker_holds_slot()
-> Result<(), String> {
    let gate = CallGate::new();
    let retry_gate = CallGate::new();
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Error("old failure".to_owned()),
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Blocked {
            gate: retry_gate.clone(),
            outcome: Outcome::Absent,
        },
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    let _release = ReleaseOnDrop(gate.clone());
    let _retry_release = ReleaseOnDrop(retry_gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(
        gate.wait_entered(Duration::from_secs(5)),
        "first probe started"
    );

    app.press("id:data-location-cancel")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);

    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_busy_rows(&mut app)?;
    assert_eq!(probe.calls(), 1, "Cancelled worker still occupies the slot");

    gate.release();
    wait_gated_worker_pending(&mut app, &probe, &retry_gate, 4, &seen, "old failure")?;
    retry_gate.release();
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, MARKER_ID, "absent")?;
    wait_summary(&mut app, LEGACY_MIGRATION_SUMMARY)?;
    assert_eq!(probe.calls(), 6);
    assert_history_never_contains(&seen, "old failure");
    Ok(())
}

#[test]
fn retry_while_worker_in_flight_fails_fast_and_retry_after_release_starts() -> Result<(), String> {
    let old_gate = CallGate::new();
    let retry_gate = CallGate::new();
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Blocked {
            gate: old_gate.clone(),
            outcome: Outcome::Absent,
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Blocked {
            gate: retry_gate.clone(),
            outcome: Outcome::Present,
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Present),
    ]));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    let _old_release = ReleaseOnDrop(old_gate.clone());
    let _retry_release = ReleaseOnDrop(retry_gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(old_gate.wait_entered(Duration::from_secs(5)));
    assert!(probe.wait_calls(1, Duration::from_secs(5)));

    // Repeated Retry while the single worker is blocked fails fast and does
    // not submit unbounded blocking tasks.
    for _ in 0..5 {
        app.press("id:data-location-retry")?;
    }
    app.settle();
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_busy_rows(&mut app)?;
    assert_eq!(probe.calls(), 1, "busy Retry must not start another worker");

    old_gate.release();
    wait_gated_worker_pending(
        &mut app,
        &probe,
        &retry_gate,
        4,
        &seen,
        CHECKED_ABSENT_SUMMARY,
    )?;

    // A repeated Retry while the replacement ticket is active is ignored.
    app.press("id:data-location-retry")?;
    app.settle();
    assert_eq!(probe.calls(), 4, "duplicate active Retry must be ignored");
    wait_summary(&mut app, CHECKING_SUMMARY)?;
    wait_all_statuses(&mut app, "checking")?;

    retry_gate.release();
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_status(&mut app, "dev.nekowite.app", "absent")?;
    wait_status(&mut app, MARKER_ID, "present-unverified")?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    assert_eq!(probe.calls(), 6);
    assert_history_never_contains(&seen, CHECKED_ABSENT_SUMMARY);
    Ok(())
}

#[test]
fn retry_ignores_stale_old_failure_after_slot_is_released() -> Result<(), String> {
    let old_gate = CallGate::new();
    let retry_gate = CallGate::new();
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Blocked {
            gate: old_gate.clone(),
            outcome: Outcome::Error("old failure".to_owned()),
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Blocked {
            gate: retry_gate.clone(),
            outcome: Outcome::Present,
        },
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    let _old_release = ReleaseOnDrop(old_gate.clone());
    let _retry_release = ReleaseOnDrop(retry_gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(old_gate.wait_entered(Duration::from_secs(5)));
    assert!(probe.wait_calls(1, Duration::from_secs(5)));

    app.press("id:data-location-retry")?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_busy_rows(&mut app)?;
    assert_eq!(probe.calls(), 1);

    old_gate.release();
    wait_gated_worker_pending(&mut app, &probe, &retry_gate, 4, &seen, "old failure")?;
    retry_gate.release();
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, MARKER_ID, "absent")?;
    wait_summary(&mut app, CONFLICT_SUMMARY)?;
    assert_eq!(probe.calls(), 6);
    assert_history_never_contains(&seen, "old failure");
    Ok(())
}

#[test]
fn navigating_from_panel_invalidates_ticket_and_home_templates_stay_operable() -> Result<(), String>
{
    let gate = CallGate::new();
    let retry_gate = CallGate::new();
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Absent,
        },
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Blocked {
            gate: retry_gate.clone(),
            outcome: Outcome::Absent,
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    let _release = ReleaseOnDrop(gate.clone());
    let _retry_release = ReleaseOnDrop(retry_gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    wait_summary(&mut app, CHECKING_SUMMARY)?;

    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches("id:data-location-panel")?);
    assert!(!app.screen().matches(SUMMARY)?);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_busy_rows(&mut app)?;
    assert_eq!(probe.calls(), 1);

    gate.release();
    wait_gated_worker_pending(
        &mut app,
        &probe,
        &retry_gate,
        4,
        &seen,
        LEGACY_MIGRATION_SUMMARY,
    )?;
    retry_gate.release();
    wait_all_statuses(&mut app, "absent")?;
    wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;
    assert_eq!(probe.calls(), 6);
    assert_history_never_contains(&seen, LEGACY_MIGRATION_SUMMARY);
    app.press("id:data-location-cancel")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);
    Ok(())
}
