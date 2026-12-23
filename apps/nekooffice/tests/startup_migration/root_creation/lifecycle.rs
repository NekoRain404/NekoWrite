use super::super::*;
use super::support::*;
use super::{wait_absent, wait_present};

use nekooffice_migration::fresh_root::FreshRootRefusal;

#[test]
fn confirm_controls_invalidate_with_zero_create() -> Result<(), String> {
    // Retry from the confirmation surface replaces the snapshot with a new
    // read-only check and never calls create.
    let mut script = all_absent_script();
    script.extend([
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]);
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press("id:data-location-retry")?;
    wait_absent(&mut app, CONFIRM_PANEL)?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    assert_eq!(probe.calls(), 6);
    assert_eq!(
        port.create_count(),
        0,
        "Retry from confirmation creates nothing"
    );

    // Close/Cancel from the confirmation surface close the panel and create
    // nothing.
    for control in ["id:data-location-close", "id:data-location-cancel"] {
        let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
        let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
        let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_confirm(&mut app)?;
        app.press(control)?;
        app.wait_for("id:page-home")?;
        assert!(!app.screen().matches("id:data-location-panel")?);
        assert!(!app.screen().matches(CONFIRM_PANEL)?);
        assert_eq!(port.create_count(), 0, "{control} creates nothing");
    }
    Ok(())
}

#[test]
fn navigation_from_confirmation_discards_old_snapshot_with_zero_create() -> Result<(), String> {
    let mut script = all_absent_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(CONFIRM_PANEL)?);
    assert_eq!(port.create_count(), 0);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    assert_eq!(probe.calls(), 6, "reopening runs a fresh check");
    confirm_and_wait_result(&mut app)?;
    wait_result_kind(&mut app, "success")?;
    assert_eq!(port.create_count(), 1);
    app.settle();
    assert_eq!(port.create_count(), 1, "old snapshot is never reused");
    Ok(())
}

#[test]
fn running_cancel_sets_flag_and_pre_mkdir_cancel_reports_no_change() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: Reply::CancelledBeforeMkdir,
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    assert_eq!(port.creates()[0].cancelled_after_wait, None);
    app.press(RUNNING_CANCEL)?;
    wait_until(
        &mut app,
        |app| view_text(app, "id:create-root-running-message").contains("Cancellation requested"),
        "cancel request feedback",
    )?;
    gate.release();
    wait_present(&mut app, RESULT_PANEL)?;
    wait_result_kind(&mut app, "no-change")?;
    assert_eq!(
        view_text(&app, RESULT_MESSAGE),
        "Creation was cancelled before the folder was created. Nothing was changed."
    );
    assert_eq!(
        port.creates()[0].cancelled_after_wait,
        Some(true),
        "CancelFlag must reach the in-flight port"
    );
    assert_eq!(port.create_count(), 1);
    assert_eq!(probe.calls(), 3, "creation never runs the read-only probe");
    Ok(())
}

#[test]
fn running_cancel_after_possible_side_effect_reports_may_have_changed() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: Reply::ResidueOnCancel,
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    app.press(RUNNING_CANCEL)?;
    gate.release();
    wait_present(&mut app, RESULT_PANEL)?;
    wait_result_kind(&mut app, "may-have-changed")?;
    let message = view_text(&app, RESULT_MESSAGE);
    assert!(message.contains("residue"), "{message}");
    assert_no_forbidden_success_words(&message, "cancel residue");
    assert!(!message.to_lowercase().contains("unchanged"), "{message}");
    assert_eq!(port.creates()[0].cancelled_after_wait, Some(true));
    assert_eq!(port.create_count(), 1);
    Ok(())
}

#[test]
fn running_surface_exposes_one_accessible_close_button() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: Reply::Success,
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    assert_eq!(
        app.screen().count("role:button[Close]")?,
        1,
        "the running surface must expose exactly one accessible Close button"
    );
    assert!(
        !app.screen().matches("id:data-location-close")?,
        "the duplicate legacy Close button must not render on the running surface"
    );
    app.press("role:button[Close]")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    gate.release();
    assert_eq!(
        port.wait_for_cancel_observation(0, Duration::from_secs(5)),
        Some(true),
        "Close must cancel the in-flight CancelFlag"
    );
    app.settle();
    assert_eq!(port.create_count(), 1);
    Ok(())
}

#[test]
fn close_while_creating_cancels_flag_and_discards_late_success() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: Reply::Success,
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    let seen = observe_texts(&mut app);
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    app.press(RUNNING_CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(RESULT_PANEL)?);
    gate.release();
    assert_eq!(
        port.wait_for_cancel_observation(0, Duration::from_secs(5)),
        Some(true)
    );
    app.settle();
    assert_history_never_contains(&seen, SUCCESS_TEXT);
    assert_history_never_contains(&seen, "Empty folder structure observed");
    assert_eq!(port.create_count(), 1);
    assert!(app.screen().matches("id:page-home")?);
    Ok(())
}

#[test]
fn close_while_creating_discards_late_failure() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: Reply::Refused(FreshRootRefusal::BaseMissing),
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    let seen = observe_texts(&mut app);
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    app.press(RUNNING_CLOSE)?;
    app.wait_for("id:page-home")?;
    gate.release();
    assert_eq!(
        port.wait_for_cancel_observation(0, Duration::from_secs(5)),
        Some(true)
    );
    app.settle();
    assert_history_never_contains(&seen, "does not exist");
    assert_history_never_contains(&seen, "Nothing was created");
    assert!(!app.screen().matches(RESULT_PANEL)?);
    assert_eq!(port.create_count(), 1);
    Ok(())
}

#[test]
fn navigation_while_creating_cancels_flag_drops_late_success_and_reuses_slot() -> Result<(), String>
{
    let gate = CallGate::new();
    let mut script = all_absent_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: Reply::Success,
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_busy_rows(&mut app)?;
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    assert_eq!(
        probe.calls(),
        3,
        "the in-flight create still holds the single worker slot; no check probe starts"
    );
    assert_eq!(port.create_count(), 1);
    let seen = observe_texts(&mut app);
    gate.release();
    assert_eq!(
        port.wait_for_cancel_observation(0, Duration::from_secs(5)),
        Some(true)
    );
    app.settle();
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_busy_rows(&mut app)?;
    assert_history_never_contains(&seen, SUCCESS_TEXT);
    assert_eq!(port.create_count(), 1, "late success is dropped");
    retry_until_probe_call(&mut app, &probe, 6)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;
    wait_present(&mut app, CREATE_BUTTON)?;
    assert_eq!(port.create_count(), 1, "new check never creates");
    Ok(())
}

#[test]
fn retry_while_creating_reuses_slot_busy_and_drops_late_success() -> Result<(), String> {
    let gate = CallGate::new();
    let mut script = all_absent_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: Reply::Success,
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    app.press("id:data-location-retry")?;
    wait_absent(&mut app, RUNNING_PANEL)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_busy_rows(&mut app)?;
    assert_eq!(probe.calls(), 3, "busy Retry launches no second worker");
    assert_eq!(port.create_count(), 1);
    let seen = observe_texts(&mut app);
    gate.release();
    assert_eq!(
        port.wait_for_cancel_observation(0, Duration::from_secs(5)),
        Some(true)
    );
    app.settle();
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_busy_rows(&mut app)?;
    assert_history_never_contains(&seen, SUCCESS_TEXT);
    assert_eq!(port.create_count(), 1);
    retry_until_probe_call(&mut app, &probe, 6)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_BUTTON)?;
    assert_eq!(port.create_count(), 1);
    Ok(())
}

#[test]
fn close_while_creating_discards_late_panic_and_releases_slot() -> Result<(), String> {
    let gate = CallGate::new();
    let mut script = all_absent_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeFreshRootPort::new(vec![CreateStep::Blocked {
        gate: gate.clone(),
        reply: Reply::Panic,
    }]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    let seen = observe_texts(&mut app);
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    app.press(RUNNING_CLOSE)?;
    app.wait_for("id:page-home")?;
    gate.release();
    assert_eq!(
        port.wait_for_cancel_observation(0, Duration::from_secs(5)),
        Some(true)
    );
    app.settle();
    assert_history_never_contains(&seen, "worker failed");
    assert!(!app.screen().matches(RESULT_PANEL)?);
    open_panel(&mut app)?;
    wait_all_absent_retrying_busy(&mut app)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.create_count(), 1);
    Ok(())
}

#[test]
fn create_worker_panic_maps_to_failed_and_releases_slot() -> Result<(), String> {
    let mut script = all_absent_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Panic)]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    confirm_and_wait_result(&mut app)?;
    wait_result_kind(&mut app, "failed")?;
    let message = view_text(&app, RESULT_MESSAGE);
    assert!(message.contains("worker failed"), "{message}");
    assert!(!message.to_lowercase().contains("absent"), "{message}");
    assert_no_forbidden_success_words(&message, "worker panic");
    assert_eq!(port.create_count(), 1);
    app.press(RESULT_RETRY)?;
    wait_all_absent_retrying_busy(&mut app)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.create_count(), 1, "panic result never retries create");
    Ok(())
}

#[test]
fn epoch_checked_add_overflow_at_confirm_fails_closed_without_create() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
    let props = props_with_generation_and_port(valid_plan(), &probe, u64::MAX - 1, &port);
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_result_kind(&mut app, "rejected")?;
    let message = view_text(&app, RESULT_MESSAGE);
    assert!(message.contains("epoch overflow"), "{message}");
    assert_eq!(port.create_count(), 0, "overflow must never call create");
    assert_eq!(probe.calls(), 3);
    assert!(!app.screen().matches(CONFIRM_ACTION)?);
    Ok(())
}
