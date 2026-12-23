use super::super::*;
use super::support::*;
use super::wait_present;

fn assert_action_hidden_for(
    name: &str,
    script: Vec<ScriptedCall>,
    statuses: [&str; 3],
    summary: &str,
) -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    for (row_id, status) in ROW_IDS.iter().zip(statuses) {
        wait_status(&mut app, row_id, status)?;
    }
    wait_summary(&mut app, summary)?;
    assert!(
        !app.screen().matches(PREVIEW_ACTION)?,
        "{name}: preview action must stay hidden"
    );
    assert!(!app.screen().matches(PREVIEW_PANEL)?, "{name}: no panel");
    assert_eq!(port.calls(), 0, "{name}: no preview port call");
    Ok(())
}

#[test]
fn legacy_only_complete_check_shows_preview_action_with_exact_label() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    assert_eq!(view_text(&app, PREVIEW_ACTION), PREVIEW_ACTION_TEXT);
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    assert_eq!(port.calls(), 0);
    assert_eq!(probe.calls(), 3);
    Ok(())
}

#[test]
fn other_check_outcomes_and_configuration_failure_never_offer_preview() -> Result<(), String> {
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
            "failed",
            vec![
                ScriptedCall::Immediate(Outcome::Error("Permission denied".to_owned())),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            ["failed", "present-unverified", "absent"],
            INDETERMINATE_SUMMARY,
        ),
        (
            "conflict-new-item",
            vec![
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Present),
            ],
            [
                "present-unverified",
                "present-unverified",
                "present-unverified",
            ],
            RECONCILIATION_SUMMARY,
        ),
    ];
    for (name, script, statuses, summary) in cases {
        assert_action_hidden_for(name, script, statuses, summary)?;
    }

    let mut swapped = valid_plan();
    swapped.candidates.swap(0, 1);
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(swapped, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert_eq!(port.calls(), 0);
    assert_eq!(probe.calls(), 0);
    Ok(())
}

#[test]
fn checking_busy_and_overflow_states_hide_preview_action_with_zero_port_calls() -> Result<(), String>
{
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(vec![ScriptedCall::Blocked {
        gate: gate.clone(),
        outcome: Outcome::Present,
    }]));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.settle();
    wait_summary(&mut app, CHECKING_SUMMARY)?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert_eq!(port.calls(), 0);

    // Closing invalidates the ticket, but the blocked worker still owns the
    // single shared lease; a reopened check fails busy and offers no preview.
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_busy_rows(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert_eq!(port.calls(), 0);
    assert_eq!(probe.calls(), 1);
    gate.release();

    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let port = FakeRootInventoryPort::new(Vec::new());
    let props = props_with_generation_and_port(valid_plan(), &probe, u64::MAX, &port);
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_failed_rows(&mut app, OVERFLOW_DETAIL)?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert_eq!(port.calls(), 0);
    assert_eq!(probe.calls(), 0);
    Ok(())
}

#[test]
fn creation_and_observation_surfaces_still_win_and_offer_no_preview() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;
    wait_present(&mut app, "id:create-empty-root")?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    app.press("id:create-empty-root")?;
    app.wait_for("id:create-root-confirm-panel")?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    assert_eq!(port.calls(), 0);

    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let port = FakeRootInventoryPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_present(&mut app, "id:observe-existing-root")?;
    assert!(!app.screen().matches(PREVIEW_ACTION)?);
    assert_eq!(port.calls(), 0);
    Ok(())
}
