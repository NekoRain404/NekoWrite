use super::super::*;
use super::support::*;
use super::{wait_absent, wait_present};

use nekooffice_app::startup_migration::pending_open::parse_invocation;
use std::path::Path;

#[test]
fn unavailable_default_port_fails_closed_and_props_keep_pointer_semantics() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    confirm_and_wait_result(&mut app)?;
    wait_result_kind(&mut app, "no-change")?;
    assert_eq!(
        view_text(&app, RESULT_MESSAGE),
        "Safe folder creation is not supported on this filesystem or platform. Nothing was created."
    );
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    let lower = view_text(&app, RESULT_MESSAGE).to_lowercase();
    assert!(!lower.contains("success"), "{lower}");
    assert!(!lower.contains("verified"), "{lower}");
    assert!(!lower.contains("migrated"), "{lower}");

    let plan = valid_plan();
    let probe: Arc<dyn RootProbe + Send + Sync> = probe_arc(&probe);
    let first = FakeFreshRootPort::new(Vec::new());
    let second = FakeFreshRootPort::new(Vec::new());
    let a =
        AppProps::new(plan.clone(), Arc::clone(&probe)).with_fresh_root_port(fake_port_arc(&first));
    let b =
        AppProps::new(plan.clone(), Arc::clone(&probe)).with_fresh_root_port(fake_port_arc(&first));
    let c = AppProps::new(plan, probe).with_fresh_root_port(fake_port_arc(&second));
    assert!(a == b, "same injected fresh-root port compares by pointer");
    assert!(
        a != c,
        "different injected fresh-root port compares unequal"
    );
    Ok(())
}

#[test]
fn pending_queue_is_preserved_through_confirmed_creation() -> Result<(), String> {
    let snapshot = parse_invocation(&[OsString::from("/tmp/nko129-pending.md")], None::<&Path>);
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
    let props = AppProps::with_pending_open(valid_plan(), probe_arc(&probe), snapshot)
        .with_fresh_root_port(fake_port_arc(&port));
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");

    open_confirm(&mut app)?;
    assert!(!app.screen().matches("id:pending-open-panel")?);
    confirm_and_wait_result(&mut app)?;
    wait_result_kind(&mut app, "success")?;
    assert!(!app.screen().matches("id:pending-open-panel")?);
    assert_eq!(port.create_count(), 1);

    app.press(RESULT_CLOSE)?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");
    assert!(
        view_text(&app, "id:pending-open-first-path").contains("nko129-pending.md"),
        "pending open is not consumed by creation"
    );
    assert!(app.screen().matches("id:pending-open-cancel-first")?);
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    Ok(())
}

#[test]
fn configuration_failure_checking_and_generation_overflow_offer_no_create() -> Result<(), String> {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from("relative/xdg")),
        home: None,
    });
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let port = FakeFreshRootPort::new(Vec::new());
    let mut app = start_headless(props_with_port(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    app.wait_for("id:data-location-config-failed")?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    assert!(!app.screen().matches(OBSERVE_BUTTON)?);
    assert_eq!(probe.calls(), 0);
    assert_eq!(port.create_count(), 0);

    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Absent,
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let port = FakeFreshRootPort::new(Vec::new());
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.settle();
    wait_summary(&mut app, CHECKING_SUMMARY)?;
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    assert!(!app.screen().matches(OBSERVE_BUTTON)?);
    assert_eq!(port.create_count(), 0);
    gate.release();
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_BUTTON)?;
    assert_eq!(port.create_count(), 0);

    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let port = FakeFreshRootPort::new(Vec::new());
    let props = AppProps::with_initial_generation(valid_plan(), probe_arc(&probe), u64::MAX)
        .with_fresh_root_port(fake_port_arc(&port));
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_failed_rows(&mut app, OVERFLOW_DETAIL)?;
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    assert!(!app.screen().matches(OBSERVE_BUTTON)?);
    assert_eq!(probe.calls(), 0);
    assert_eq!(port.create_count(), 0);
    Ok(())
}

type ObserveCase<'a> = (&'a str, Vec<ScriptedCall>, [&'a str; 3], &'a str, bool);

#[test]
fn observe_entry_is_offered_only_for_new_location_present() -> Result<(), String> {
    let cases: [ObserveCase; 4] = [
        (
            "new",
            vec![
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            ["present-unverified", "absent", "absent"],
            NEW_LOCATION_SUMMARY,
            true,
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
            false,
        ),
        (
            "both",
            vec![
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            ["present-unverified", "present-unverified", "absent"],
            CONFLICT_SUMMARY,
            false,
        ),
        (
            "failed",
            vec![
                ScriptedCall::Immediate(Outcome::Error("Permission denied".to_owned())),
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            ["failed", "absent", "absent"],
            INDETERMINATE_SUMMARY,
            false,
        ),
    ];
    for (name, script, statuses, summary, expect_observe) in cases {
        let probe = Arc::new(ScriptedProbe::new(script));
        let port = FakeFreshRootPort::new(Vec::new());
        let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        for (row_id, status) in ROW_IDS.iter().zip(statuses) {
            wait_status(&mut app, row_id, status)?;
        }
        wait_summary(&mut app, summary)?;
        assert!(
            !app.screen().matches(CREATE_BUTTON)?,
            "{name}: no create entry"
        );
        assert_eq!(
            app.screen().matches(OBSERVE_BUTTON)?,
            expect_observe,
            "{name}: observe entry"
        );
        assert_eq!(port.create_count(), 0);
        assert_eq!(port.observe_count(), 0);
    }
    Ok(())
}

#[test]
fn result_close_and_fresh_check_keep_navigation_and_cancel_working() -> Result<(), String> {
    let mut script = all_absent_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    confirm_and_wait_result(&mut app)?;
    wait_result_kind(&mut app, "success")?;
    app.press(RESULT_CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);
    app.wait_for("id:check-data-locations")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_BUTTON)?;
    app.press("id:data-location-cancel")?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches("id:data-location-panel")?);
    assert_eq!(port.create_count(), 1);
    Ok(())
}

#[test]
fn retry_check_during_checking_removes_create_entry() -> Result<(), String> {
    // A blocked read-only worker occupies the single slot. The stale create
    // entry must disappear on Retry before the new check finishes.
    let gate = CallGate::new();
    let mut script = all_absent_script();
    script.extend([
        ScriptedCall::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Present,
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]);
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(Reply::Success)]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_confirm(&mut app)?;
    app.press(CONFIRM_CANCEL)?;
    wait_absent(&mut app, CONFIRM_PANEL)?;
    app.press("id:data-location-retry")?;
    wait_present(&mut app, "id:data-location-panel")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.settle();
    wait_summary(&mut app, CHECKING_SUMMARY)?;
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    assert!(!app.screen().matches(CONFIRM_ACTION)?);
    gate.release();
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    assert!(!app.screen().matches(CREATE_BUTTON)?);
    assert_eq!(port.create_count(), 0);
    Ok(())
}
