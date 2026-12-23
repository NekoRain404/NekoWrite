use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_migration::migration_intent::{MarkerSlotFailure, MigrationIntentOutcome};
use std::fs;

#[test]
fn running_surface_copy_cancel_before_publish_reports_not_published_cancelled() -> Result<(), String>
{
    let fixture = Fixture::new("cancel-before-publish");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(
        vec![BindStep::BlockedDelegate { gate: gate.clone() }],
        Vec::new(),
    );
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert_eq!(view_text(&app, RUNNING_TITLE), RUNNING_TITLE_TEXT);
    assert_eq!(view_text(&app, RUNNING_MESSAGE), RUNNING_MESSAGE_TEXT);
    assert_eq!(view_text(&app, RUNNING_NOTE), RUNNING_NOTE_TEXT);
    assert!(app.screen().matches(RUNNING_CANCEL)?);
    assert!(app.screen().matches(RUNNING_CLOSE)?);
    assert!(!app.screen().matches(CONFIRM_PANEL)?);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert!(port.wait_bind_calls(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));

    app.press(RUNNING_CANCEL)?;
    wait_text(&mut app, RUNNING_MESSAGE, RUNNING_CANCEL_MESSAGE_TEXT)?;
    assert!(app.screen().matches(RUNNING_PANEL)?);
    assert!(
        !app.screen().matches(OUTCOME_PANEL)?,
        "Cancel keeps ticket/epoch/Running until the worker returns"
    );
    app.settle();
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 0);

    gate.release();
    wait_outcome(
        &mut app,
        NOT_RECORDED_TITLE,
        MigrationIntentOutcome::NotPublishedCancelled.message(),
    )?;
    assert_eq!(
        view_text(&app, OUTCOME_MESSAGE),
        "Recording was cancelled before the marker was published. This attempt did not create a marker."
    );
    assert_marker_absent(&base);
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 0);
    assert!(app.screen().matches(RECHECK)?);
    assert!(app.screen().matches(OUTCOME_CLOSE)?);
    assert!(!app.screen().matches("id:migration-intent-retry")?);
    Ok(())
}

#[test]
fn running_cancel_after_publish_reports_unconfirmed_with_marker_present() -> Result<(), String> {
    let fixture = Fixture::new("cancel-after-publish");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(
        vec![BindStep::Delegate],
        vec![InspectStep::Blocked {
            gate: gate.clone(),
            outcome: failed(MarkerSlotFailure::Unavailable),
        }],
    );
    let mut app = start_headless(props_with_marker(plan.clone(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_inspect_calls(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    let written = fs::read(marker_path(&base)).expect("marker published before read-back");
    assert_eq!(written, encode_marker_record(&plan, 1, 2));

    app.press(RUNNING_CANCEL)?;
    wait_text(&mut app, RUNNING_MESSAGE, RUNNING_CANCEL_MESSAGE_TEXT)?;
    assert!(app.screen().matches(RUNNING_PANEL)?);
    gate.release();
    wait_outcome(
        &mut app,
        NOT_CONFIRMED_TITLE,
        MigrationIntentOutcome::Unconfirmed.message(),
    )?;
    let message = view_text(&app, OUTCOME_MESSAGE);
    assert!(message.contains("could not be confirmed"));
    assert!(message.contains("may or may not exist"));
    assert_no_no_marker_claim(&message, "post-publish cancel");
    assert_eq!(
        fs::read(marker_path(&base)).expect("marker remains"),
        written
    );
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 1);
    Ok(())
}

#[test]
fn running_close_clears_state_discards_late_success_and_releases_lease() -> Result<(), String> {
    let fixture = Fixture::new("running-close");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let expected = encode_marker_record(&plan, 1, 2);
    let gate = CallGate::new();
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(
        vec![BindStep::Delegate],
        vec![InspectStep::Blocked {
            gate: gate.clone(),
            outcome: present(expected),
        }],
    );
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_inspect_calls(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert!(
        marker_path(&base).exists(),
        "post-publish worker is blocked in read-back inspect"
    );

    app.press(RUNNING_CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);

    gate.release();
    app.settle();
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert_history_never_contains(&seen, RECORDED_TITLE);
    assert_history_never_contains(&seen, RECORDED_MESSAGE);
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 1);

    open_intent_check_after_release(&mut app)?;
    assert_eq!(probe.calls(), 6);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    Ok(())
}

#[test]
fn navigation_while_running_discards_late_failure_and_releases_lease() -> Result<(), String> {
    let fixture = Fixture::new("navigate-running");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let gate = CallGate::new();
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(
        vec![BindStep::BlockedFail {
            gate: gate.clone(),
            failure: MarkerSlotFailure::PermissionDenied,
        }],
        Vec::new(),
    );
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    assert!(!app.screen().matches(DATA_LOCATION_PANEL)?);
    gate.release();
    app.settle();
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert_history_never_contains(&seen, "permission denied");
    open_intent_check_after_release(&mut app)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 0);
    assert_marker_absent(&base);
    Ok(())
}

#[test]
fn late_panic_after_close_is_discarded_and_lease_recovers() -> Result<(), String> {
    let fixture = Fixture::new("late-panic");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let gate = CallGate::new();
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(
        vec![BindStep::BlockedPanic { gate: gate.clone() }],
        Vec::new(),
    );
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    let seen = observe_texts(&mut app);
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press(RUNNING_CLOSE)?;
    app.wait_for("id:page-home")?;
    gate.release();
    open_intent_check_after_release(&mut app)?;
    assert_history_never_contains(&seen, "worker stopped unexpectedly");
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert_eq!(port.bind_count(), 1);
    assert_eq!(probe.calls(), 6);
    Ok(())
}

#[test]
fn worker_panic_maps_to_worker_failed_and_releases_lease_without_claiming_no_marker()
-> Result<(), String> {
    let fixture = Fixture::new("worker-panic");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(vec![BindStep::Panic], Vec::new());
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(
        &mut app,
        NOT_CONFIRMED_TITLE,
        MigrationIntentOutcome::WorkerFailed.message(),
    )?;
    let message = view_text(&app, OUTCOME_MESSAGE);
    assert!(message.contains("intent worker stopped unexpectedly"));
    assert!(message.contains("may or may not exist"));
    assert_no_no_marker_claim(&message, "worker panic");
    assert_marker_absent(&base);
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 0);

    app.press(OUTCOME_CLOSE)?;
    app.wait_for("id:page-home")?;
    open_intent_ready(&mut app)?;
    assert_eq!(probe.calls(), 6, "lease released after worker panic");
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    Ok(())
}
