use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_app::startup_migration::pending_open::parse_invocation;
use std::path::Path;

#[test]
fn pending_queue_is_preserved_through_the_intent_confirmation_flow() -> Result<(), String> {
    let fixture = Fixture::new("pending");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let snapshot = parse_invocation(&[OsString::from("/tmp/nko129-pending.md")], None::<&Path>);
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], vec![InspectStep::Delegate]);
    let props = AppProps::with_pending_open(plan, probe_arc(&probe), snapshot)
        .with_marker_slot(slot_port_arc(&port));
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");
    open_intent_confirm(&mut app)?;
    assert!(!app.screen().matches("id:pending-open-panel")?);
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(&mut app, RECORDED_TITLE, RECORDED_MESSAGE)?;
    app.press(OUTCOME_CLOSE)?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");
    assert!(view_text(&app, "id:pending-open-first-path").contains("nko129-pending.md"));
    assert!(app.screen().matches("id:pending-open-cancel-first")?);
    assert_eq!(port.bind_count(), 1);
    Ok(())
}

#[test]
fn check_retry_after_confirm_cancel_invalidates_snapshot_and_hides_intent_action()
-> Result<(), String> {
    let mut script = legacy_script();
    script.extend([
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]);
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_CANCEL)?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;
    assert!(app.screen().matches(INTENT_ACTION)?);
    app.press("id:data-location-retry")?;
    wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;
    wait_present(&mut app, CREATE_ACTION)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert!(!app.screen().matches(CONFIRM_PANEL)?);
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn navigation_from_confirm_clears_intent_state_and_advances_epoch() -> Result<(), String> {
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(CONFIRM_PANEL)?);
    assert!(!app.screen().matches(DATA_LOCATION_PANEL)?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_intent_ready(&mut app)?;
    assert_eq!(
        probe.calls(),
        6,
        "navigation invalidates the checked snapshot"
    );
    assert!(!app.screen().matches(CONFIRM_PANEL)?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn outcome_navigation_and_note_remain_operable_after_recording() -> Result<(), String> {
    let fixture = Fixture::new("navigate-outcome");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], vec![InspectStep::Delegate]);
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(&mut app, RECORDED_TITLE, RECORDED_MESSAGE)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    assert!(!app.screen().matches(DATA_LOCATION_PANEL)?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().matches("id:note-tabs")?);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    open_intent_ready(&mut app)?;
    assert_eq!(
        probe.calls(),
        6,
        "navigation invalidates and reopening checks"
    );
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 1);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    Ok(())
}

#[test]
fn preview_creation_and_observation_actions_remain_available_in_their_own_states()
-> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_ready(&mut app)?;
    assert!(app.screen().matches(PREVIEW_ACTION)?);
    assert_eq!(
        view_text(&app, PREVIEW_ACTION),
        "Preview legacy data (read-only)"
    );
    assert!(!app.screen().matches(CREATE_ACTION)?);
    assert!(!app.screen().matches(OBSERVE_ACTION)?);
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    Ok(())
}

#[test]
fn props_marker_slot_pointer_equality_and_old_constructors_stay_valid() {
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let probe_dyn: Arc<dyn RootProbe + Send + Sync> = probe_arc(&probe);
    let first = AppProps::new(plan.clone(), Arc::clone(&probe_dyn));
    let second = AppProps::new(plan.clone(), Arc::clone(&probe_dyn));
    assert!(
        first == second,
        "default unavailable marker port shares one pointer"
    );

    let port_a = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let port_b = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let a = AppProps::new(plan.clone(), Arc::clone(&probe_dyn))
        .with_marker_slot(slot_port_arc(&port_a));
    let b = AppProps::new(plan.clone(), Arc::clone(&probe_dyn))
        .with_marker_slot(slot_port_arc(&port_a));
    let c = AppProps::new(plan.clone(), Arc::clone(&probe_dyn))
        .with_marker_slot(slot_port_arc(&port_b));
    assert!(a == b, "same marker slot compares by pointer");
    assert!(a != c, "different marker slot compares unequal");
    assert!(a != first);

    let seeded = AppProps::new(plan.clone(), Arc::clone(&probe_dyn))
        .with_marker_slot(slot_port_arc(&port_a))
        .with_migration_intent_ticket_seed(7);
    assert!(seeded != a, "hidden seed participates in props equality");

    let _ = AppProps::with_initial_generation(plan.clone(), Arc::clone(&probe_dyn), 4);
    let _ = AppProps::with_pending_open(plan, probe_dyn, parse_invocation(&[], None::<&Path>));
}

#[test]
fn default_unavailable_marker_port_fails_closed_with_slot_unavailable() -> Result<(), String> {
    let fixture = Fixture::new("default-port");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(
        &mut app,
        NOT_RECORDED_TITLE,
        "The marker location could not be opened because of an operating-system error. No marker was created by this attempt.",
    )?;
    assert_marker_absent(&base);
    app.press(OUTCOME_CLOSE)?;
    app.wait_for("id:page-home")?;
    open_intent_ready(&mut app)?;
    assert_eq!(probe.calls(), 6, "failed start releases the shared lease");
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    Ok(())
}
