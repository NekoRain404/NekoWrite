use super::super::*;
use super::support::*;
use super::wait_present;

#[test]
fn action_visible_only_for_four_complete_marker_present_combinations() -> Result<(), String> {
    let cases = [
        (Outcome::Absent, Outcome::Absent, "absent", "absent"),
        (
            Outcome::Absent,
            Outcome::Present,
            "absent",
            "present-unverified",
        ),
        (
            Outcome::Present,
            Outcome::Absent,
            "present-unverified",
            "absent",
        ),
        (
            Outcome::Present,
            Outcome::Present,
            "present-unverified",
            "present-unverified",
        ),
    ];
    for (new, legacy, new_status, legacy_status) in cases {
        let probe = Arc::new(ScriptedProbe::new(script(new, legacy, Outcome::Present)));
        let port = FakeSlot::new(Vec::new());
        let mut app = start_headless(props(current_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_status(&mut app, "nekooffice", new_status)?;
        wait_status(&mut app, "dev.nekowite.app", legacy_status)?;
        wait_status(&mut app, "nekooffice.migration", "present-unverified")?;
        wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
        wait_present(&mut app, ACTION)?;
        wait_text(&mut app, ACTION, ACTION_TEXT)?;
        assert_eq!(port.bind_count(), 0);
        assert_eq!(port.inspect_count(), 0);
        assert_eq!(probe.calls(), 3);
    }
    Ok(())
}

#[test]
fn action_hidden_for_non_marker_present_failed_and_malformed_plans() -> Result<(), String> {
    let cases: [(&str, Vec<ScriptedCall>, &str); 5] = [
        (
            "both-present-marker-absent",
            script(Outcome::Present, Outcome::Present, Outcome::Absent),
            CONFLICT_SUMMARY,
        ),
        (
            "new-only",
            script(Outcome::Present, Outcome::Absent, Outcome::Absent),
            NEW_LOCATION_SUMMARY,
        ),
        (
            "absent",
            script(Outcome::Absent, Outcome::Absent, Outcome::Absent),
            CHECKED_ABSENT_SUMMARY,
        ),
        (
            "legacy-only",
            script(Outcome::Absent, Outcome::Present, Outcome::Absent),
            LEGACY_MIGRATION_SUMMARY,
        ),
        (
            "failed-probe-with-marker-present",
            script(
                Outcome::Error("Permission denied".to_owned()),
                Outcome::Present,
                Outcome::Present,
            ),
            INDETERMINATE_SUMMARY,
        ),
    ];
    for (name, script, summary) in cases {
        let probe = Arc::new(ScriptedProbe::new(script));
        let port = FakeSlot::new(Vec::new());
        let mut app = start_headless(props(current_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_summary(&mut app, summary)?;
        assert!(
            !app.screen().matches(ACTION)?,
            "{name}: review action must stay hidden"
        );
        assert!(!app.screen().matches(PANEL)?);
        assert_eq!(port.bind_count(), 0, "{name}");
        assert_eq!(port.inspect_count(), 0, "{name}");
    }

    let mut swapped = current_plan();
    swapped.candidates.swap(0, 1);
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props(swapped, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert!(!app.screen().matches(ACTION)?);
    assert_eq!(probe.calls(), 0);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn checking_overflow_and_busy_states_hide_action_with_zero_inspect() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Absent,
        },
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Present),
    ]));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.settle();
    wait_summary(&mut app, CHECKING_SUMMARY)?;
    assert!(!app.screen().matches(ACTION)?);
    assert_eq!(port.inspect_count(), 0);
    gate.release();
    wait_present(&mut app, ACTION)?;
    assert_eq!(port.inspect_count(), 0);

    // A worker holding the shared lease (blocked review) hides the action and
    // keeps a reopened check busy; no extra inspect happens.
    let gate2 = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(script(
        Outcome::Absent,
        Outcome::Present,
        Outcome::Present,
    )));
    let port = FakeSlot::new(vec![InspectStep::Blocked {
        gate: gate2.clone(),
        outcome: present_bytes(record_bytes_for(&current_plan())),
    }]);
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    let _release2 = ReleaseOnDrop(gate2.clone());
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(gate2.wait_entered(Duration::from_secs(5)));
    assert!(!app.screen().matches(ACTION)?);
    app.press(RUNNING_CLOSE)?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_busy_rows(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert!(!app.screen().matches(ACTION)?);
    assert_eq!(port.inspect_count(), 1);
    assert_eq!(port.bind_count(), 0);

    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props_generation(current_plan(), &probe, &port, u64::MAX))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert!(!app.screen().matches(ACTION)?);
    assert_eq!(probe.calls(), 0);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn check_never_inspects_marker_and_click_inspects_once_with_zero_bind() -> Result<(), String> {
    let plan = current_plan();
    let mut probe_script = marker_present_script();
    probe_script.extend(marker_present_script());
    probe_script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let port = FakeSlot::new(vec![
        InspectStep::Result(present_bytes(record_bytes_for(&plan))),
        InspectStep::Result(present_bytes(record_bytes_for(&plan))),
    ]);
    let caller_thread = std::thread::current().id();
    let mut app = start_headless(props(plan.clone(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0, "Check only probes existence");

    app.press(ACTION)?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    assert_eq!(port.inspect_count(), 1);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(
        port.inspect_bases(),
        vec![b"/tmp/nko-reconciliation-app-xdg".to_vec()]
    );
    assert_ne!(
        port.inspect_threads()[0],
        caller_thread,
        "inspect runs off the UI thread"
    );

    app.press(RECHECK)?;
    wait_present(&mut app, DATA_LOCATION_PANEL)?;
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, "nekooffice.migration", "present-unverified")?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    wait_present(&mut app, ACTION)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.inspect_count(), 1, "Recheck uses Check, not inspect");
    app.press(ACTION)?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    assert_eq!(port.inspect_count(), 2);
    assert_eq!(port.bind_count(), 0);
    Ok(())
}

#[test]
fn retry_and_new_check_invalidate_reconciliation_snapshot_and_hide_action() -> Result<(), String> {
    let mut probe_script = marker_present_script();
    probe_script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press("id:data-location-retry")?;
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, "nekooffice.migration", "present-unverified")?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    wait_present(&mut app, ACTION)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.inspect_count(), 0);
    Ok(())
}

#[test]
fn other_non_idle_views_never_offer_or_render_reconciliation() -> Result<(), String> {
    let legacy_only = || script(Outcome::Absent, Outcome::Present, Outcome::Absent);
    let probe = Arc::new(ScriptedProbe::new(legacy_only()));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, LEGACY_MIGRATION_SUMMARY)?;
    assert!(!app.screen().matches(ACTION)?);
    app.press("id:legacy-preview-action")?;
    wait_present(&mut app, "id:legacy-preview-panel")?;
    assert!(!app.screen().matches(ACTION)?);
    assert!(!app.screen().matches(PANEL)?);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 0);

    let probe = Arc::new(ScriptedProbe::new(legacy_only()));
    let port = FakeSlot::new(Vec::new());
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, LEGACY_MIGRATION_SUMMARY)?;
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
fn malformed_plans_never_probe_or_offer_reconciliation() -> Result<(), String> {
    let base = current_plan();
    let mut duplicate = base.clone();
    duplicate.candidates.push(base.candidates[0].clone());
    let mut missing = base.clone();
    missing.candidates.pop();
    let mut extra = base.clone();
    let mut extra_candidate = base.candidates[0].clone();
    extra_candidate.id = "unexpected";
    extra.candidates.push(extra_candidate);
    let mut reordered = base.clone();
    reordered.candidates.swap(0, 1);
    for (name, plan) in [
        ("duplicate", duplicate),
        ("missing", missing),
        ("extra", extra),
        ("reordered", reordered),
    ] {
        let probe = Arc::new(ScriptedProbe::new(Vec::new()));
        let port = FakeSlot::new(Vec::new());
        let mut app = start_headless(props(plan, &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
        assert!(
            !app.screen().matches(ACTION)?,
            "{name}: review action must stay hidden"
        );
        assert!(!app.screen().matches(PANEL)?);
        assert_eq!(probe.calls(), 0, "{name}: malformed plan never probes");
        assert_eq!(port.bind_count(), 0, "{name}");
        assert_eq!(port.inspect_count(), 0, "{name}");
    }
    Ok(())
}
