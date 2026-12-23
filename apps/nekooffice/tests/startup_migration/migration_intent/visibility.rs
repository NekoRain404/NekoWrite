use super::super::*;
use super::support::*;
use super::wait_present;

fn assert_intent_action_hidden(
    name: &str,
    script: Vec<ScriptedCall>,
    statuses: [&str; 3],
    summary: &str,
) -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    for (row_id, status) in ROW_IDS.iter().zip(statuses) {
        wait_status(&mut app, row_id, status)?;
    }
    wait_summary(&mut app, summary)?;
    assert!(
        !app.screen().matches(INTENT_ACTION)?,
        "{name}: intent action must stay hidden"
    );
    assert!(!app.screen().matches(CONFIRM_PANEL)?);
    assert_eq!(port.bind_count(), 0, "{name}: no bind call");
    assert_eq!(port.inspect_count(), 0, "{name}: no inspect call");
    Ok(())
}

#[test]
fn action_visible_only_for_complete_unique_legacy_only_marker_absent() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_ready(&mut app)?;
    assert_eq!(view_text(&app, INTENT_ACTION), INTENT_ACTION_TEXT);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);

    let cases: [(&str, Vec<ScriptedCall>, [&str; 3], &str); 6] = [
        (
            "both",
            vec![
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            ["present-unverified", "present-unverified", "absent"],
            CONFLICT_SUMMARY,
        ),
        (
            "new",
            vec![
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            ["present-unverified", "absent", "absent"],
            NEW_LOCATION_SUMMARY,
        ),
        (
            "absent",
            vec![
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            ["absent", "absent", "absent"],
            CHECKED_ABSENT_SUMMARY,
        ),
        (
            "marker",
            vec![
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Present),
            ],
            ["absent", "absent", "present-unverified"],
            RECONCILIATION_SUMMARY,
        ),
        (
            "legacy-with-marker-present",
            vec![
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Present),
            ],
            ["absent", "present-unverified", "present-unverified"],
            RECONCILIATION_SUMMARY,
        ),
        (
            "failed",
            vec![
                ScriptedCall::Immediate(Outcome::Error("Permission denied".to_owned())),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            ["failed", "present-unverified", "absent"],
            INDETERMINATE_SUMMARY,
        ),
    ];
    for (name, script, statuses, summary) in cases {
        assert_intent_action_hidden(name, script, statuses, summary)?;
    }

    let mut swapped = valid_plan();
    swapped.candidates.swap(0, 1);
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(swapped, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn checking_busy_and_overflow_states_hide_action_with_zero_port_calls() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(vec![ScriptedCall::Blocked {
        gate: gate.clone(),
        outcome: Outcome::Present,
    }]));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.settle();
    wait_summary(&mut app, CHECKING_SUMMARY)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);

    // Closing while the probe worker still owns the single lease leaves a
    // reopened check busy; the intent action stays hidden with zero port use.
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_busy_rows(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert_eq!(probe.calls(), 1);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    gate.release();

    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let props = props_with_generation(valid_plan(), &probe, u64::MAX, &port);
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_failed_rows(&mut app, OVERFLOW_DETAIL)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert_eq!(probe.calls(), 0);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn marker_present_check_never_calls_inspect_and_hides_intent_and_preview_actions()
-> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, "nekooffice.migration", "present-unverified")?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert!(!app.screen().matches(CREATE_ACTION)?);
    assert!(!app.screen().matches(OBSERVE_ACTION)?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(
        port.inspect_count(),
        0,
        "Check never inspects marker content"
    );
    Ok(())
}

#[test]
fn action_hides_while_preview_creation_or_observation_views_are_non_idle() -> Result<(), String> {
    let mut legacy_twice = legacy_script();
    legacy_twice.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(legacy_twice));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_ready(&mut app)?;
    assert!(app.screen().matches(PREVIEW_ACTION)?);
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert!(!app.screen().matches(DATA_LOCATION_PANEL)?);
    app.press("id:legacy-preview-cancel")?;
    app.wait_for("id:page-home")?;
    open_intent_ready(&mut app)?;
    assert!(app.screen().matches(INTENT_ACTION)?);

    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;
    wait_present(&mut app, CREATE_ACTION)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    app.press(CREATE_ACTION)?;
    wait_present(&mut app, "id:create-root-confirm-panel")?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    assert!(!app.screen().matches(CONFIRM_PANEL)?);
    app.press("id:create-root-confirm-cancel")?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;

    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let port = FakeMarkerSlotPort::new(Vec::new(), Vec::new());
    let mut app = start_headless(props_with_marker(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_present(&mut app, OBSERVE_ACTION)?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    app.press(OBSERVE_ACTION)?;
    wait_present(&mut app, "id:observe-root-panel")?;
    assert!(!app.screen().matches(INTENT_ACTION)?);
    Ok(())
}

#[test]
fn intent_surfaces_take_priority_and_other_views_are_hidden() -> Result<(), String> {
    let fixture = Fixture::new("priority");
    let base = fixture.base("xdg");
    let plan = plan_for_base(&base);
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(
        vec![BindStep::BlockedDelegate { gate: gate.clone() }],
        vec![InspectStep::Delegate],
    );
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    assert!(app.screen().matches(CONFIRM_PANEL)?);
    for selector in [
        DATA_LOCATION_PANEL,
        PREVIEW_PANEL,
        INTENT_ACTION,
        PREVIEW_ACTION,
        CREATE_ACTION,
        OBSERVE_ACTION,
    ] {
        assert!(
            !app.screen().matches(selector)?,
            "{selector} hidden in Confirm"
        );
    }
    app.press(CONFIRM_BUTTON)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    for selector in [
        CONFIRM_PANEL,
        DATA_LOCATION_PANEL,
        PREVIEW_PANEL,
        INTENT_ACTION,
        PREVIEW_ACTION,
        CREATE_ACTION,
        OBSERVE_ACTION,
    ] {
        assert!(
            !app.screen().matches(selector)?,
            "{selector} hidden in Running"
        );
    }
    gate.release();
    wait_present(&mut app, OUTCOME_PANEL)?;
    assert_eq!(view_text(&app, OUTCOME_TITLE), RECORDED_TITLE);
    for selector in [
        CONFIRM_PANEL,
        RUNNING_PANEL,
        DATA_LOCATION_PANEL,
        PREVIEW_PANEL,
        INTENT_ACTION,
        PREVIEW_ACTION,
        CREATE_ACTION,
        OBSERVE_ACTION,
    ] {
        assert!(
            !app.screen().matches(selector)?,
            "{selector} hidden in Outcome"
        );
    }
    Ok(())
}
