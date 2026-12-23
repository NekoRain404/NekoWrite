use super::super::*;
use super::support::*;
use super::wait_present;

use std::sync::Arc;

#[test]
fn copy_feedback_clears_on_check_actions_that_return_without_invalidate() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_check_all_absent(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    app.press("id:create-empty-root")?;
    wait_present(&mut app, "id:create-root-confirm-panel")?;
    app.press("id:create-root-confirm-cancel")?;
    wait_present(&mut app, "id:data-location-panel")?;
    assert!(!app.screen().matches(STATUS)?);
    assert!(!app.screen().matches(PENDING)?);
    assert!(!app.screen().matches(ERROR)?);
    assert!(app.screen().enabled(CHECK_COPY)?);

    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    app.press("id:migration-intent-action")?;
    wait_present(&mut app, "id:migration-intent-confirm-panel")?;
    app.press("id:migration-intent-confirm-cancel")?;
    wait_present(&mut app, "id:data-location-panel")?;
    assert!(!app.screen().matches(STATUS)?);
    assert!(!app.screen().matches(PENDING)?);
    assert!(!app.screen().matches(ERROR)?);
    assert!(app.screen().enabled(CHECK_COPY)?);
    assert_eq!(
        app.screen().clipboard(),
        Some(expected_legacy_report().as_str()),
        "clearing feedback does not roll back the clipboard"
    );
    Ok(())
}

#[test]
fn close_cancel_retry_and_navigation_clear_feedback_and_late_state() -> Result<(), String> {
    for control in ["id:data-location-close", "id:data-location-cancel"] {
        let mut script = legacy_script();
        script.extend(legacy_script());
        let probe = Arc::new(ScriptedProbe::new(script));
        let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
        app.wait_for("id:page-home")?;
        open_check_legacy(&mut app)?;
        wait_present(&mut app, CHECK_COPY)?;
        app.press(CHECK_COPY)?;
        wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
        let copied = app.screen().clipboard().expect("report").to_owned();
        app.press(control)?;
        app.wait_for("id:page-home")?;
        open_check_legacy(&mut app)?;
        assert!(!app.screen().matches(STATUS)?, "{control}");
        assert!(!app.screen().matches(PENDING)?);
        assert!(!app.screen().matches(ERROR)?);
        assert!(app.screen().enabled(CHECK_COPY)?);
        assert_eq!(app.screen().clipboard(), Some(copied.as_str()));
    }

    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    let first_report = app.screen().clipboard().expect("first report").to_owned();
    app.press("id:data-location-retry")?;
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_summary(&mut app, LEGACY_MIGRATION_SUMMARY)?;
    wait_present(&mut app, CHECK_COPY)?;
    assert!(!app.screen().matches(STATUS)?);
    assert!(!app.screen().matches(PENDING)?);
    assert!(!app.screen().matches(ERROR)?);
    assert_eq!(
        app.screen().clipboard(),
        Some(first_report.as_str()),
        "result change after click does not alter the copied report"
    );

    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    let copied = app.screen().clipboard().expect("report").to_owned();
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!app.screen().matches(STATUS)?);
    assert!(!app.screen().matches(PENDING)?);
    assert!(!app.screen().matches(ERROR)?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    assert!(!app.screen().matches(STATUS)?);
    assert_eq!(app.screen().clipboard(), Some(copied.as_str()));
    Ok(())
}

#[test]
fn preview_observe_and_reconciliation_actions_reset_old_copy_feedback() -> Result<(), String> {
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    app.press("id:legacy-preview-action")?;
    wait_present(&mut app, "id:legacy-preview-panel")?;
    app.press("id:legacy-preview-cancel")?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    assert!(!app.screen().matches(STATUS)?);
    assert!(!app.screen().matches(PENDING)?);
    assert!(app.screen().enabled(CHECK_COPY)?);

    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    app.press("id:observe-existing-root")?;
    wait_present(&mut app, "id:observe-root-panel")?;
    assert!(!app.screen().matches(STATUS)?);
    app.press("id:observe-root-close")?;
    app.wait_for("id:page-home")?;

    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeMarkerSlotPort::new(vec![InspectStep::Immediate(Err(
        nekooffice_migration::migration_intent::MarkerSlotFailure::Unavailable,
    ))]);
    let mut app = start_headless(
        AppProps::new(valid_plan(), probe_arc(&probe)).with_marker_slot(port.clone()),
    )?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    app.press(RECONCILIATION_ACTION)?;
    wait_present(&mut app, RECONCILIATION_OUTCOME)?;
    assert!(!app.screen().matches(STATUS)?);
    assert!(!app.screen().matches(CHECK_COPY)?);
    Ok(())
}
