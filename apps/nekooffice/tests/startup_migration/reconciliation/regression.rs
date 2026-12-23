use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_app::startup_migration::pending_open::parse_invocation;
use nekooffice_migration::migration_intent::MarkerSlotFailure;
use std::path::Path;

fn assert_reachable(app: &Headless, selector: &str) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or(format!("missing layout for {selector}"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be reachable"
    );
    let bounds = layout.bounds;
    assert!(
        bounds.origin.x.0 >= 0.0 && bounds.origin.y.0 >= 0.0,
        "{selector}: {bounds:?}"
    );
    assert!(
        bounds.origin.x.0 + bounds.size.width.0 <= 960.0,
        "{selector} inside 960 width: {bounds:?}"
    );
    assert!(
        bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
        "{selector} inside 640 height: {bounds:?}"
    );
    Ok(())
}

#[test]
fn pending_queue_is_preserved_through_review_flow() -> Result<(), String> {
    let plan = current_plan();
    let snapshot = parse_invocation(
        &[std::ffi::OsString::from("/tmp/nko129-pending.md")],
        None::<&Path>,
    );
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeSlot::new(vec![InspectStep::Result(present_bytes(record_bytes_for(
        &plan,
    )))]);
    let props = AppProps::with_pending_open(plan, probe_arc(&probe), snapshot)
        .with_marker_slot(slot_arc(&port));
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");
    open_review_ready(&mut app)?;
    assert!(!app.screen().matches("id:pending-open-panel")?);
    app.press(ACTION)?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    app.press(CLOSE)?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");
    assert!(view_text(&app, "id:pending-open-first-path").contains("nko129-pending.md"));
    assert!(app.screen().matches("id:pending-open-cancel-first")?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 1);
    Ok(())
}

#[test]
fn existing_check_creation_observation_preview_and_intent_flows_remain_unchanged()
-> Result<(), String> {
    // All absent: fresh-root creation stays available and review is hidden.
    let probe = Arc::new(ScriptedProbe::new(script(
        Outcome::Absent,
        Outcome::Absent,
        Outcome::Absent,
    )));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;
    wait_present(&mut app, "id:create-empty-root")?;
    assert!(!app.screen().matches(ACTION)?);
    app.press("id:create-empty-root")?;
    wait_present(&mut app, "id:create-root-confirm-panel")?;
    assert!(!app.screen().matches(ACTION)?);
    assert!(!app.screen().matches(PANEL)?);
    app.press("id:create-root-confirm-cancel")?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;

    // New location present: observation stays available and review is hidden.
    let probe = Arc::new(ScriptedProbe::new(script(
        Outcome::Present,
        Outcome::Absent,
        Outcome::Absent,
    )));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_present(&mut app, "id:observe-existing-root")?;
    assert!(!app.screen().matches(ACTION)?);
    app.press("id:observe-existing-root")?;
    wait_present(&mut app, "id:observe-root-panel")?;
    assert!(!app.screen().matches(ACTION)?);
    assert!(!app.screen().matches(PANEL)?);

    // Legacy-only: preview and intent confirmation stay available.
    let probe = Arc::new(ScriptedProbe::new(script(
        Outcome::Absent,
        Outcome::Present,
        Outcome::Absent,
    )));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, LEGACY_MIGRATION_SUMMARY)?;
    wait_present(&mut app, "id:legacy-preview-action")?;
    wait_present(&mut app, "id:migration-intent-action")?;
    assert!(!app.screen().matches(ACTION)?);
    app.press("id:migration-intent-action")?;
    wait_present(&mut app, "id:migration-intent-confirm-panel")?;
    assert!(!app.screen().matches(ACTION)?);
    assert!(!app.screen().matches(PANEL)?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn navigation_and_note_stay_operable_after_review_outcome() -> Result<(), String> {
    let plan = current_plan();
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeSlot::new(vec![InspectStep::Result(present_bytes(record_bytes_for(
        &plan,
    )))]);
    let mut app = start_headless(props(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(PANEL)?);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().matches("id:note-tabs")?);
    assert!(!app.screen().matches(PANEL)?);
    assert!(!app.screen().matches(OUTCOME_PANEL)?);
    Ok(())
}

#[test]
fn review_surface_offers_no_migrate_delete_or_write_control() -> Result<(), String> {
    let plan = current_plan();
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeSlot::new(vec![InspectStep::Result(present_bytes(record_bytes_for(
        &plan,
    )))]);
    let mut app = start_headless(props(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    for selector in [
        "id:reconciliation-migrate",
        "id:reconciliation-delete",
        "id:reconciliation-confirm",
        "id:reconciliation-retry",
        "id:reconciliation-running-cancel",
        "id:reconciliation-running-close",
        "id:migration-intent-confirm",
        "id:create-empty-root",
        "id:observe-existing-root",
        "id:legacy-preview-action",
        "id:data-location-panel",
        "id:data-location-retry",
        "id:data-location-close",
        "id:data-location-cancel",
    ] {
        assert!(
            !app.screen().matches(selector)?,
            "{selector} must not be offered"
        );
    }
    assert!(app.screen().matches(RECHECK)?);
    assert!(app.screen().matches(CLOSE)?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 1);
    Ok(())
}

#[test]
fn marker_removed_or_slot_failed_after_check_maps_to_exact_status() -> Result<(), String> {
    for (inspect, expected) in [
        (InspectStep::Result(absent_outcome()), MARKER_ABSENT_TEXT),
        (
            InspectStep::Result(failed_outcome(MarkerSlotFailure::UnsafePath)),
            SLOT_UNSAFE_PATH_TEXT,
        ),
        (
            InspectStep::Result(failed_outcome(MarkerSlotFailure::BaseMissing)),
            SLOT_BASE_MISSING_TEXT,
        ),
    ] {
        let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
        let port = FakeSlot::new(vec![inspect]);
        let mut app = start_headless(props(current_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_review_ready(&mut app)?;
        app.press(ACTION)?;
        wait_outcome(&mut app, expected)?;
        assert_no_record_fields(&app)?;
        assert_eq!(port.inspect_count(), 1);
        assert_eq!(port.bind_count(), 0);
    }
    Ok(())
}

#[test]
fn review_running_and_outcome_controls_stay_reachable_in_960x640_with_long_paths()
-> Result<(), String> {
    let long_base = format!("/tmp/nko-reconciliation-layout-{}", "x".repeat(220));
    let plan = plan_for_str(&long_base);
    let record = record_bytes_for(&plan);
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeSlot::new(vec![InspectStep::Blocked {
        gate: gate.clone(),
        outcome: present_bytes(record),
    }]);
    let mut app = start_headless(props(plan, &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.settle();
    assert_reachable(&app, RUNNING_CLOSE)?;
    assert_reachable(&app, PANEL)?;
    gate.release();
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    assert_reachable(&app, RECHECK)?;
    assert_reachable(&app, CLOSE)?;
    assert_reachable(&app, TITLE)?;
    assert!(app.screen().matches(STATUS)?);
    Ok(())
}
