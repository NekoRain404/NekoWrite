use super::support::*;
use super::*;
use nekooffice_platform::VerifiedRootRefusal;

fn run_outcome_case(
    tag: &str,
    verify: bool,
    reply: Reply,
    expected_kind: &str,
    expected_message: &str,
) -> Result<(), String> {
    let base = fresh_base(tag);
    let base_path = base_string(&base);
    let probe = Arc::new(ScriptedProbe::new(if verify {
        new_only_script()
    } else {
        all_absent_script()
    }));
    let (create_script, verify_script) = if verify {
        (Vec::new(), vec![CallStep::Immediate(reply)])
    } else {
        (vec![CallStep::Immediate(reply)], Vec::new())
    };
    let port = FakeVerifiedRootPort::new(create_script, verify_script, Vec::new());
    let mut app = start_headless(app_props(
        plan_for_base(&base_path),
        &probe,
        port_arc(&port),
    ))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    if verify {
        wait_status(&mut app, "nekooffice", "present-unverified")?;
        wait_present(&mut app, VERIFY_ACTION)?;
        app.press(VERIFY_ACTION)?;
    } else {
        wait_all_statuses(&mut app, "absent")?;
        wait_present(&mut app, CREATE_ACTION)?;
        app.press(CREATE_ACTION)?;
    }
    wait_present(&mut app, CONFIRM_PANEL)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, expected_kind)?;
    wait_text(&mut app, RESULT_MESSAGE, expected_message)?;
    assert!(!app.screen().matches(READY_PANEL)?);
    assert!(!app.screen().matches(READY_STATUS)?);
    if verify {
        assert_eq!(port.verifies().len(), 1);
        assert_eq!(port.creates().len(), 0);
    } else {
        assert_eq!(port.creates().len(), 1);
        assert_eq!(port.verifies().len(), 0);
    }
    Ok(())
}

#[test]
fn create_and_verify_mode_outcomes_map_to_exact_copy_without_false_success() -> Result<(), String> {
    for (tag, reply, kind, message) in [
        (
            "create-refused",
            Reply::Refused(VerifiedRootRefusal::BasePermissionDenied),
            "refused",
            REFUSED_CREATE_TEXT,
        ),
        (
            "create-cancel",
            Reply::Refused(VerifiedRootRefusal::Cancelled),
            "cancelled",
            CANCELLED_TEXT,
        ),
        (
            "create-may",
            Reply::MayHaveChanged,
            "may-have-changed",
            MAY_HAVE_CHANGED_TEXT,
        ),
        (
            "create-indeterminate",
            Reply::Indeterminate,
            "may-have-changed",
            MAY_HAVE_CHANGED_TEXT,
        ),
        (
            "create-panic",
            Reply::Panic,
            "may-have-changed",
            WORKER_PANIC_CREATE_TEXT,
        ),
    ] {
        run_outcome_case(tag, false, reply, kind, message)?;
    }
    for (tag, reply, kind, message) in [
        (
            "verify-refused",
            Reply::Refused(VerifiedRootRefusal::RecordInvalid),
            "refused",
            REFUSED_VERIFY_TEXT,
        ),
        (
            "verify-cancel",
            Reply::Refused(VerifiedRootRefusal::Cancelled),
            "cancelled",
            CANCELLED_TEXT,
        ),
        (
            "verify-indeterminate",
            Reply::Indeterminate,
            "indeterminate",
            INDETERMINATE_TEXT,
        ),
        (
            "verify-unexpected-may",
            Reply::MayHaveChanged,
            "indeterminate",
            INDETERMINATE_TEXT,
        ),
        (
            "verify-panic",
            Reply::Panic,
            "indeterminate",
            INDETERMINATE_TEXT,
        ),
    ] {
        run_outcome_case(tag, true, reply, kind, message)?;
    }
    for (index, refusal) in [
        VerifiedRootRefusal::BaseMissing,
        VerifiedRootRefusal::BaseNotDirectory,
        VerifiedRootRefusal::BasePermissionDenied,
        VerifiedRootRefusal::BaseUnavailable,
        VerifiedRootRefusal::UnsafeBase,
        VerifiedRootRefusal::Unsupported,
        VerifiedRootRefusal::GuardPresent,
        VerifiedRootRefusal::AlreadyPresent,
        VerifiedRootRefusal::TargetMissing,
        VerifiedRootRefusal::TargetUnsafe,
        VerifiedRootRefusal::RecordInvalid,
        VerifiedRootRefusal::RecordMismatch,
        VerifiedRootRefusal::Unavailable,
    ]
    .into_iter()
    .enumerate()
    {
        run_outcome_case(
            &format!("create-refusal-{index}"),
            false,
            Reply::Refused(refusal),
            "refused",
            REFUSED_CREATE_TEXT,
        )?;
        run_outcome_case(
            &format!("verify-refusal-{index}"),
            true,
            Reply::Refused(refusal),
            "refused",
            REFUSED_VERIFY_TEXT,
        )?;
    }
    Ok(())
}

#[test]
fn running_cancel_pre_mkdir_reports_cancelled_and_late_authorized_is_not_installed()
-> Result<(), String> {
    for (tag, reply, expected_kind, expected_message) in [
        ("cancel-pre-mkdir", Reply::Real, "cancelled", CANCELLED_TEXT),
        (
            "cancel-late-authorized",
            Reply::RealIgnoringCancel,
            "may-have-changed",
            MAY_HAVE_CHANGED_TEXT,
        ),
    ] {
        let base = fresh_base(tag);
        let base_path = base_string(&base);
        let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
        let gate = VerifiedGate::new();
        let _release = VerifiedReleaseOnDrop(gate.clone());
        let port = FakeVerifiedRootPort::new(
            vec![CallStep::Blocked {
                gate: gate.clone(),
                reply,
            }],
            Vec::new(),
            Vec::new(),
        );
        let mut app = start_headless(app_props(
            plan_for_base(&base_path),
            &probe,
            port_arc(&port),
        ))?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_all_statuses(&mut app, "absent")?;
        wait_present(&mut app, CREATE_ACTION)?;
        app.press(CREATE_ACTION)?;
        wait_present(&mut app, CONFIRM_PANEL)?;
        app.press(CONFIRM_ACTION)?;
        wait_present(&mut app, RUNNING_PANEL)?;
        assert!(port.wait_creates(1, Duration::from_secs(5)));
        assert!(gate.wait_entered(Duration::from_secs(5)));
        app.press(RUNNING_CANCEL)?;
        wait_text(&mut app, RUNNING_MESSAGE, CANCEL_REQUESTED_TEXT)?;
        assert!(port.creates()[0].cancel.is_cancelled());
        gate.release();
        wait_present(&mut app, RESULT_PANEL)?;
        wait_text(&mut app, RESULT_KIND, expected_kind)?;
        wait_text(&mut app, RESULT_MESSAGE, expected_message)?;
        assert!(!app.screen().matches(READY_PANEL)?);
        assert!(!app.screen().matches(READY_STATUS)?);
        if reply == Reply::Real {
            assert!(!base.join("nekooffice").exists());
        }
        // Lease is released after the cancelled worker returns.
        wait_until(
            &mut app,
            |app| {
                app.screen().enabled(RESULT_RETRY).unwrap_or(false)
                    || app.screen().matches(RESULT_RETRY).unwrap_or(false)
            },
            "result retry visible after cancellation",
        )?;
    }
    Ok(())
}

#[test]
fn unavailable_port_exhaustion_and_double_confirm_fail_closed() -> Result<(), String> {
    // Default unavailable port.
    let base = fresh_base("unavailable");
    let base_path = base_string(&base);
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let mut app = start_headless(AppProps::new(plan_for_base(&base_path), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_ACTION)?;
    app.press(CREATE_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "refused")?;
    wait_text(&mut app, RESULT_MESSAGE, REFUSED_CREATE_TEXT)?;
    assert!(!base.join("nekooffice").exists());

    // Ticket exhaustion.
    for (ticket_seed, generation_seed) in [(u64::MAX, 0), (0, u64::MAX)] {
        let base = fresh_base("exhausted");
        let base_path = base_string(&base);
        let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
        let port = FakeVerifiedRootPort::new(
            vec![CallStep::Immediate(Reply::Real)],
            Vec::new(),
            Vec::new(),
        );
        let props = AppProps::new(plan_for_base(&base_path), probe_arc(&probe))
            .with_verified_root_port(port_arc(&port))
            .with_verified_root_seeds(ticket_seed, generation_seed);
        let mut app = start_headless(props)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_all_statuses(&mut app, "absent")?;
        wait_present(&mut app, CREATE_ACTION)?;
        app.press(CREATE_ACTION)?;
        wait_present(&mut app, CONFIRM_PANEL)?;
        app.press(CONFIRM_ACTION)?;
        wait_present(&mut app, RESULT_PANEL)?;
        wait_text(&mut app, RESULT_KIND, "rejected")?;
        wait_text(&mut app, RESULT_MESSAGE, EXHAUSTED_TEXT)?;
        assert_eq!(port.creates().len(), 0);
        assert!(!base.join("nekooffice").exists());
    }

    // Repeated confirm press launches one worker only.
    let base = fresh_base("single-confirm");
    let base_path = base_string(&base);
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let gate = VerifiedGate::new();
    let _release = VerifiedReleaseOnDrop(gate.clone());
    let port = FakeVerifiedRootPort::new(
        vec![CallStep::Blocked {
            gate: gate.clone(),
            reply: Reply::Real,
        }],
        Vec::new(),
        Vec::new(),
    );
    let mut app = start_headless(app_props(
        plan_for_base(&base_path),
        &probe,
        port_arc(&port),
    ))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_ACTION)?;
    app.press(CREATE_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    let _ = app.press(CONFIRM_ACTION);
    let _ = app.press(CONFIRM_ACTION);
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert_eq!(port.creates().len(), 1);
    gate.release();
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "authorized")?;
    assert_eq!(port.creates().len(), 1);
    Ok(())
}

#[test]
fn non_matching_check_groups_offer_no_verified_root_action() -> Result<(), String> {
    let cases = [
        (
            "marker",
            vec![
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Present),
            ],
            RECONCILIATION_SUMMARY,
        ),
        (
            "legacy",
            vec![
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            LEGACY_MIGRATION_SUMMARY,
        ),
        (
            "conflict",
            vec![
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Present),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            CONFLICT_SUMMARY,
        ),
        (
            "failed",
            vec![
                ScriptedCall::Immediate(Outcome::Error("Permission denied".to_owned())),
                ScriptedCall::Immediate(Outcome::Absent),
                ScriptedCall::Immediate(Outcome::Absent),
            ],
            INDETERMINATE_SUMMARY,
        ),
    ];
    for (tag, script, expected_summary) in cases {
        let base = fresh_base(tag);
        let base_path = base_string(&base);
        let probe = Arc::new(ScriptedProbe::new(script));
        let port = FakeVerifiedRootPort::new(Vec::new(), Vec::new(), Vec::new());
        let mut app = start_headless(app_props(
            plan_for_base(&base_path),
            &probe,
            port_arc(&port),
        ))?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_summary(&mut app, expected_summary)?;
        assert!(!app.screen().matches(CREATE_ACTION)?);
        assert!(!app.screen().matches(VERIFY_ACTION)?);
    }
    Ok(())
}

#[test]
fn confirm_cancel_preserves_snapshot_and_old_and_new_surfaces_stay_mutually_exclusive()
-> Result<(), String> {
    let base = fresh_base("mutual");
    let base_path = base_string(&base);
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeVerifiedRootPort::new(Vec::new(), Vec::new(), Vec::new());
    let mut app = start_headless(app_props(
        plan_for_base(&base_path),
        &probe,
        port_arc(&port),
    ))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_ACTION)?;
    assert!(!present(&app, VERIFY_ACTION));
    assert!(present(&app, "id:create-empty-root"));
    assert!(present(&app, "id:data-location-panel"));

    app.press(CREATE_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    assert!(!present(&app, CREATE_ACTION));
    assert!(!present(&app, "id:create-empty-root"));
    assert!(!present(&app, "id:data-location-panel"));
    app.press(CONFIRM_CANCEL)?;
    wait_absent(&mut app, CONFIRM_PANEL)?;
    wait_present(&mut app, CREATE_ACTION)?;
    assert_eq!(
        probe.calls(),
        3,
        "confirmation cancel runs no check or worker"
    );
    assert_eq!(port.creates().len(), 0);
    assert_eq!(port.verifies().len(), 0);

    // Opening the old confirmation hides the new action; cancelling restores it.
    app.press("id:create-empty-root")?;
    wait_present(&mut app, "id:create-root-confirm-panel")?;
    assert!(!present(&app, CREATE_ACTION));
    app.press("id:create-root-confirm-cancel")?;
    wait_present(&mut app, CREATE_ACTION)?;
    assert!(!present(&app, "id:create-root-confirm-panel"));
    Ok(())
}

#[test]
fn shared_lease_busy_blocks_reopened_check_and_close_discards_late_success() -> Result<(), String> {
    let base = fresh_base("shared-lease");
    let base_path = base_string(&base);
    let mut script = all_absent_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let gate = VerifiedGate::new();
    let _release = VerifiedReleaseOnDrop(gate.clone());
    let port = FakeVerifiedRootPort::new(
        vec![CallStep::Blocked {
            gate: gate.clone(),
            reply: Reply::RealIgnoringCancel,
        }],
        Vec::new(),
        Vec::new(),
    );
    let mut app = start_headless(app_props(
        plan_for_base(&base_path),
        &probe,
        port_arc(&port),
    ))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_ACTION)?;
    app.press(CREATE_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RUNNING_PANEL)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert!(!present(&app, "id:create-empty-root"));
    assert!(!present(&app, CREATE_ACTION));

    // Closing while running invalidates the workflow and keeps the lease until
    // the blocking adapter returns.
    app.press(RUNNING_CLOSE)?;
    wait_absent(&mut app, RUNNING_PANEL)?;
    wait_present(&mut app, "id:page-home")?;
    assert!(port.creates()[0].cancel.is_cancelled());

    open_panel(&mut app)?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    assert_eq!(probe.calls(), 3, "busy lease starts no second check probe");
    wait_present(&mut app, "id:data-location-panel")?;
    gate.release();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        app.press("id:data-location-retry")?;
        if probe.wait_calls(6, Duration::from_millis(50)) {
            break;
        }
        if Instant::now() >= deadline {
            return Err("timed out waiting for retry check after lease release".to_owned());
        }
    }
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_ACTION)?;
    // Late Authorized from the closed worker was discarded: no ready panel and
    // no result panel leaked into the fresh check.
    assert!(!present(&app, READY_PANEL));
    assert!(!present(&app, RESULT_PANEL));
    assert_eq!(port.creates().len(), 1);
    Ok(())
}

#[test]
fn result_retry_rechecks_then_allows_a_fresh_authorization() -> Result<(), String> {
    let base = fresh_base("result-retry");
    let base_path = base_string(&base);
    let mut script = all_absent_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeVerifiedRootPort::new(
        vec![
            CallStep::Immediate(Reply::Refused(VerifiedRootRefusal::BasePermissionDenied)),
            CallStep::Immediate(Reply::Real),
        ],
        Vec::new(),
        Vec::new(),
    );
    let mut app = start_headless(app_props(
        plan_for_base(&base_path),
        &probe,
        port_arc(&port),
    ))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_ACTION)?;
    app.press(CREATE_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "refused")?;
    assert!(present(&app, RESULT_RETRY));
    assert!(app.screen().enabled(RESULT_RETRY)?);
    app.press(RESULT_RETRY)?;
    wait_absent(&mut app, RESULT_PANEL)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_ACTION)?;
    app.press(CREATE_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "authorized")?;
    assert!(present(&app, READY_PANEL));
    assert_eq!(port.creates().len(), 2);
    Ok(())
}

#[test]
fn recheck_worker_panic_invalidates_handle_and_hides_ready() -> Result<(), String> {
    let base = fresh_base("recheck-panic");
    let base_path = base_string(&base);
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeVerifiedRootPort::new(
        vec![CallStep::Immediate(Reply::Real)],
        Vec::new(),
        vec![CheckStep::Immediate(CheckReply::Panic)],
    );
    let mut app = start_headless(app_props(
        plan_for_base(&base_path),
        &probe,
        port_arc(&port),
    ))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_ACTION)?;
    app.press(CREATE_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "authorized")?;
    app.press(RESULT_CLOSE)?;
    wait_absent(&mut app, RESULT_PANEL)?;
    open_panel(&mut app)?;
    wait_present(&mut app, READY_PANEL)?;
    app.press(RECHECK)?;
    wait_present(&mut app, INVALID_PANEL)?;
    wait_text(&mut app, INVALID_STATUS, INVALID_TEXT)?;
    assert!(!present(&app, READY_PANEL));
    assert!(!present(&app, RECHECK));
    assert!(!present(&app, CREATE_ACTION));
    assert!(!present(&app, VERIFY_ACTION));
    Ok(())
}

#[test]
fn old_limited_create_then_new_only_offers_verify_without_recreating() -> Result<(), String> {
    let base = fresh_base("old-then-new");
    let base_path = base_string(&base);
    let mut script = all_absent_script();
    script.extend(new_only_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let props = AppProps::new(plan_for_base(&base_path), probe_arc(&probe))
        .with_fresh_root_port(Arc::new(nekooffice_platform::LinuxFreshRootPort::new()))
        .with_verified_root_port(Arc::new(nekooffice_platform::LinuxVerifiedRootPort::new()));
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, "id:create-empty-root")?;
    app.press("id:create-empty-root")?;
    wait_present(&mut app, "id:create-root-confirm-panel")?;
    app.press("id:create-root-confirm")?;
    wait_present(&mut app, "id:create-root-result-panel")?;
    let record_before =
        std::fs::read(base.join("nekooffice/.nekooffice-root")).expect("old record");
    app.press("id:create-root-close")?;
    wait_present(&mut app, "id:page-home")?;
    open_panel(&mut app)?;
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_status(&mut app, "dev.nekowite.app", "absent")?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_present(&mut app, VERIFY_ACTION)?;
    assert!(!present(&app, CREATE_ACTION));
    app.press(VERIFY_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "authorized")?;
    wait_present(&mut app, READY_PANEL)?;
    assert_eq!(
        std::fs::read(base.join("nekooffice/.nekooffice-root")).expect("record after"),
        record_before
    );
    Ok(())
}
