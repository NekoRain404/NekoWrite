use super::*;

#[test]
fn home_panel_shows_read_only_statuses_cancel_returns_home_and_nav_still_works()
-> Result<(), String> {
    let base = "/tmp/nko129-app-xdg";
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    assert!(app.screen().matches("id:check-data-locations")?);

    open_panel(&mut app)?;
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_status(&mut app, "dev.nekowite.app", "absent")?;
    wait_status(&mut app, MARKER_ID, "absent")?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    assert_eq!(
        view_text(&app, "id:data-location-path-nekooffice"),
        format!("{base}/nekooffice")
    );
    assert_eq!(
        view_text(&app, "id:data-location-path-dev.nekowite.app"),
        format!("{base}/dev.nekowite.app")
    );
    assert_eq!(
        view_text(&app, &format!("id:data-location-path-{MARKER_ID}")),
        format!("{base}/nekooffice.migration")
    );
    let marker_row = view_text(&app, &format!("id:data-location-row-{MARKER_ID}"));
    assert!(
        marker_row.contains("Pending migration intent marker"),
        "{marker_row}"
    );
    assert!(!marker_row.contains("data location"), "{marker_row}");
    assert!(!app.screen().matches("text:/no data/i")?);
    assert_eq!(
        probe.call_paths(),
        expected_paths(base),
        "each ordered target is probed once"
    );
    assert_eq!(probe.calls(), 3);
    assert!(!app.screen().matches("id:page-home")?);

    app.press("id:data-location-cancel")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);
    assert!(!app.screen().matches(SUMMARY)?);
    assert!(app.screen().matches("id:check-data-locations")?);

    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

#[test]
fn probe_error_marks_its_row_failed_and_other_row_still_maps() -> Result<(), String> {
    let base = "/tmp/nko129-app-xdg";
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Error("Permission denied".to_owned())),
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_status(&mut app, "nekooffice", "failed")?;
    wait_detail(&mut app, "nekooffice", "Permission denied")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, MARKER_ID, "absent")?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert_eq!(probe.call_paths(), expected_paths(base));
    Ok(())
}

#[test]
fn worker_panic_join_error_marks_rows_failed_and_releases_worker_slot() -> Result<(), String> {
    let base = "/tmp/nko129-app-xdg";
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Panic),
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "failed")?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    let detail = view_text(&app, "id:data-location-detail-nekooffice");
    assert!(detail.contains("worker failed"), "{detail}");
    assert!(detail.contains("panicked"), "{detail}");
    wait_detail(&mut app, "dev.nekowite.app", &detail)?;
    wait_detail(&mut app, MARKER_ID, &detail)?;
    assert_eq!(
        probe.call_paths(),
        vec![format!("{base}/nekooffice").into_bytes()],
        "panic stops the worker at the first probe"
    );

    app.press("id:data-location-retry")?;
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_status(&mut app, "dev.nekowite.app", "absent")?;
    wait_status(&mut app, MARKER_ID, "absent")?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    assert_eq!(probe.calls(), 4, "panic must release the worker slot");
    assert_eq!(
        probe.call_paths(),
        [
            vec![format!("{base}/nekooffice").into_bytes()],
            expected_paths(base)
        ]
        .concat()
    );
    Ok(())
}

#[test]
fn u64_max_generation_overflow_fails_without_starting_a_worker() -> Result<(), String> {
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let props = AppProps::with_initial_generation(plan, probe_arc(&probe), u64::MAX);
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_failed_rows(&mut app, OVERFLOW_DETAIL)?;
    assert_eq!(probe.calls(), 0);

    for _ in 0..3 {
        app.press("id:data-location-retry")?;
        app.settle();
        wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
        wait_failed_rows(&mut app, OVERFLOW_DETAIL)?;
        assert_eq!(probe.calls(), 0, "overflow must not launch a worker");
    }
    Ok(())
}

#[test]
fn relative_warning_and_failed_configuration_row_are_visible_without_probe() -> Result<(), String> {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from("relative/xdg")),
        home: None,
    });
    assert!(plan.configuration_failure.is_some());
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    app.wait_for("id:data-location-config-failed")?;
    app.wait_for("id:data-location-warning")?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert_eq!(view_text(&app, "id:data-location-status-config"), "failed");
    let warning = view_text(&app, "id:data-location-warning");
    assert!(warning.contains("XDG_DATA_HOME"), "{warning}");
    assert!(warning.contains("relative/xdg"), "{warning}");
    let detail = view_text(&app, "id:data-location-detail-config");
    assert!(detail.contains("HOME"), "{detail}");
    assert_eq!(probe.calls(), 0);
    assert!(!app.screen().matches("text:/no data/i")?);

    app.press("id:data-location-retry")?;
    app.settle();
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert_eq!(probe.calls(), 0, "configuration failure never probes");

    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);
    Ok(())
}

#[test]
fn invalid_plan_reports_configuration_failure_and_indeterminate_without_probe() -> Result<(), String>
{
    let mut plan = valid_plan();
    plan.candidates.swap(0, 1);
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert_eq!(view_text(&app, "id:data-location-status-config"), "failed");
    assert!(view_text(&app, "id:data-location-detail-config").contains("out of order"));
    assert_eq!(probe.calls(), 0);
    app.press("id:data-location-retry")?;
    app.settle();
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert_eq!(probe.calls(), 0, "invalid plan never probes");
    Ok(())
}
