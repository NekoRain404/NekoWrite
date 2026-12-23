use super::super::*;
use super::support::*;
use super::wait_present;

use std::sync::Arc;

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
fn check_and_review_copy_actions_and_feedback_fit_960x640() -> Result<(), String> {
    let long_base = format!("/tmp/nko-{}", "segment-".repeat(30));
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(long_base.into()),
        home: None,
    });
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    assert_reachable(&app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    assert_reachable(&app, STATUS)?;
    assert_reachable(&app, CHECK_COPY)?;

    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeMarkerSlotPort::new(vec![InspectStep::Immediate(present_marker(
        record_bytes_for_plan(&plan),
    ))]);
    let mut app =
        start_headless(AppProps::new(plan, probe_arc(&probe)).with_marker_slot(port.clone()))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_status(&mut app, "nekooffice.migration", "present-unverified")?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    app.press(RECONCILIATION_ACTION)?;
    wait_present(&mut app, RECONCILIATION_OUTCOME)?;
    wait_present(&mut app, REVIEW_COPY)?;
    assert_reachable(&app, REVIEW_COPY)?;
    app.press(REVIEW_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    assert_reachable(&app, STATUS)?;
    assert_reachable(&app, REVIEW_COPY)?;
    Ok(())
}
