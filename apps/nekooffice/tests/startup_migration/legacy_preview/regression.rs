use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_app::startup_migration::pending_open::parse_invocation;
use std::path::Path;

#[test]
fn props_default_root_inventory_port_shares_pointer_and_old_constructors_stay_valid() {
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let probe_dyn: Arc<dyn RootProbe + Send + Sync> = probe_arc(&probe);
    let first = AppProps::new(plan.clone(), Arc::clone(&probe_dyn));
    let second = AppProps::new(plan.clone(), Arc::clone(&probe_dyn));
    assert!(
        first == second,
        "default unavailable port shares one pointer"
    );

    let port_a = FakeRootInventoryPort::new(Vec::new());
    let port_b = FakeRootInventoryPort::new(Vec::new());
    let a = AppProps::new(plan.clone(), Arc::clone(&probe_dyn))
        .with_root_inventory_port(port_arc(&port_a));
    let b = AppProps::new(plan.clone(), Arc::clone(&probe_dyn))
        .with_root_inventory_port(port_arc(&port_a));
    let c = AppProps::new(plan.clone(), Arc::clone(&probe_dyn))
        .with_root_inventory_port(port_arc(&port_b));
    assert!(a == b, "same injected inventory port compares by pointer");
    assert!(a != c, "different injected inventory port compares unequal");
    assert!(a != first);

    let _ = AppProps::with_initial_generation(plan.clone(), Arc::clone(&probe_dyn), 4);
    let _ = AppProps::with_pending_open(plan, probe_dyn, parse_invocation(&[], None::<&Path>));
}

#[test]
fn pending_queue_is_preserved_across_the_preview_flow() -> Result<(), String> {
    let snapshot = parse_invocation(&[OsString::from("/tmp/nko129-pending.md")], None::<&Path>);
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
        Vec::new(),
        None,
    )))]);
    let props = AppProps::with_pending_open(valid_plan(), probe_arc(&probe), snapshot)
        .with_root_inventory_port(port_arc(&port));
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");
    open_legacy_check(&mut app)?;
    assert!(!app.screen().matches("id:pending-open-panel")?);
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    wait_text(&mut app, PREVIEW_COUNT, "Top-level entries listed: 0")?;
    app.press(PREVIEW_CLOSE)?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");
    assert!(view_text(&app, "id:pending-open-first-path").contains("nko129-pending.md"));
    assert!(app.screen().matches("id:pending-open-cancel-first")?);
    assert_eq!(port.calls(), 1);
    Ok(())
}

#[test]
fn legacy_check_keeps_existing_actions_absent_and_check_panel_unchanged() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    assert!(!app.screen().matches("id:create-empty-root")?);
    assert!(!app.screen().matches("id:observe-existing-root")?);
    assert_eq!(
        view_text(&app, "id:data-location-path-dev.nekowite.app"),
        LEGACY_ROOT_RAW
    );
    assert_eq!(view_text(&app, SUMMARY), LEGACY_MIGRATION_SUMMARY);
    assert!(app.screen().matches("id:data-location-retry")?);
    assert!(app.screen().matches("id:data-location-close")?);
    assert!(app.screen().matches("id:data-location-cancel")?);
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert_eq!(port.calls(), 0);
    Ok(())
}

#[test]
fn preview_result_navigation_and_check_actions_do_not_regress_home_templates_or_note()
-> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
        Vec::new(),
        None,
    )))]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    wait_text(&mut app, PREVIEW_COUNT, "Top-level entries listed: 0")?;
    assert!(app.screen().matches("id:note-tabs")?);
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    wait_present(&mut app, "id:check-data-locations")?;
    assert!(app.screen().matches("id:note-tabs")?);
    assert!(!app.screen().matches("id:page-templates")?);
    assert_eq!(port.calls(), 1);
    Ok(())
}

#[test]
fn unavailable_default_port_is_still_error_after_fresh_root_regression_surface()
-> Result<(), String> {
    // Root creation and observation action visibility for their own states is
    // covered by the existing root_creation module; legacy-only must never
    // offer either, and changing to all-absent must not inherit a preview
    // snapshot.
    let mut script = legacy_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press("id:data-location-retry")?;
    wait_until(
        &mut app,
        |app| view_text(app, SUMMARY) == CHECKED_ABSENT_SUMMARY,
        "all absent after check retry",
    )?;
    wait_present(&mut app, "id:create-empty-root")?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    app.press("id:create-empty-root")?;
    wait_present(&mut app, "id:create-root-confirm-panel")?;
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    app.press("id:create-root-confirm-cancel")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert_eq!(port.calls(), 0);
    Ok(())
}
