use super::support::*;
use super::*;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

#[test]
fn create_fresh_real_root_shows_ready_panel_and_persists_after_close() -> Result<(), String> {
    let base = fresh_base("create-flow");
    let base_path = base_string(&base);
    let mut script = all_absent_script();
    script.extend(all_absent_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let gate = VerifiedGate::new();
    let _release = VerifiedReleaseOnDrop(gate.clone());
    let port = FakeVerifiedRootPort::new(
        vec![CallStep::Blocked {
            gate: gate.clone(),
            reply: Reply::Real,
        }],
        Vec::new(),
        vec![CheckStep::Immediate(CheckReply::Current)],
    );
    let mut app = start_headless(app_props(
        plan_for_base(&base_path),
        &probe,
        port_arc(&port),
    ))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;
    wait_present(&mut app, CREATE_ACTION)?;
    assert_eq!(
        view_text(&app, CREATE_ACTION),
        "Create and use data folder…"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some(CREATE_ACTION))?
            .expect("create node")
            .name,
        "Create and use data folder…"
    );
    assert!(app.screen().matches("id:create-empty-root")?);

    app.press(CREATE_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    wait_text(&mut app, CONFIRM_TITLE, CREATE_TITLE_TEXT)?;
    wait_text(&mut app, CONFIRM_TARGET, &format!("{base_path}/nekooffice"))?;
    wait_text(&mut app, CONFIRM_IMPACT, CREATE_IMPACT_TEXT)?;
    wait_text(&mut app, CONFIRM_ACTION, "Create and use")?;
    wait_text(&mut app, CONFIRM_CANCEL, "Cancel")?;
    for selector in [
        CONFIRM_TITLE,
        CONFIRM_TARGET,
        CONFIRM_IMPACT,
        CONFIRM_ACTION,
        CONFIRM_CANCEL,
    ] {
        assert_visible(&app, selector)?;
    }
    assert!(!app.screen().matches("id:create-root-confirm-panel")?);
    assert!(!app.screen().matches("id:create-empty-root")?);

    app.press(CONFIRM_ACTION)?;
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    wait_present(&mut app, RUNNING_PANEL)?;
    wait_text(&mut app, RUNNING_TITLE, "Authorizing data folder")?;
    wait_text(&mut app, RUNNING_MESSAGE, RUNNING_TEXT)?;
    gate.release();
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "authorized")?;
    wait_text(&mut app, RESULT_MESSAGE, READY_TEXT)?;
    wait_present(&mut app, READY_PANEL)?;
    wait_text(&mut app, READY_STATUS, READY_TEXT)?;
    wait_text(&mut app, READY_TARGET, &format!("{base_path}/nekooffice"))?;
    assert!(app.screen().matches(RECHECK)?);
    for selector in [
        RESULT_KIND,
        RESULT_MESSAGE,
        RESULT_CLOSE,
        READY_PANEL,
        READY_STATUS,
        READY_TARGET,
        RECHECK,
    ] {
        assert_visible(&app, selector)?;
    }
    assert!(port.wait_creates(1, Duration::from_secs(5)));
    assert_eq!(port.creates().len(), 1);
    assert_eq!(
        port.creates()[0].target,
        OsString::from(format!("{base_path}/nekooffice"))
    );
    assert_eq!(port.creates()[0].generation, 1);
    assert!(!port.creates()[0].cancel.is_cancelled());
    assert_eq!(port.verifies().len(), 0);

    let target = base.join("nekooffice");
    assert!(target.is_dir());
    assert_eq!(
        std::fs::read_dir(&target)
            .expect("target entries")
            .map(|entry| entry.expect("entry").file_name())
            .collect::<Vec<_>>(),
        vec![OsString::from(".nekooffice-root")]
    );
    assert_eq!(
        std::fs::read_dir(&base)
            .expect("base entries")
            .map(|entry| entry.expect("entry").file_name())
            .collect::<Vec<_>>(),
        vec![OsString::from("nekooffice")]
    );
    assert!(!port.creates()[0].cancel.is_cancelled());

    app.press(RESULT_CLOSE)?;
    wait_absent(&mut app, RESULT_PANEL)?;
    wait_present(&mut app, "id:page-home")?;
    assert!(!app.screen().matches(READY_PANEL)?);

    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, READY_PANEL)?;
    wait_text(&mut app, READY_STATUS, READY_TEXT)?;
    assert!(app.screen().matches(RECHECK)?);
    assert!(!app.screen().matches(CREATE_ACTION)?);
    assert!(!app.screen().matches(VERIFY_ACTION)?);
    assert_eq!(port.creates().len(), 1);
    Ok(())
}

#[test]
fn verify_existing_real_root_allows_future_files_and_keeps_tree_unchanged() -> Result<(), String> {
    let base = fresh_base("verify-flow");
    prepare_existing_root(&base);
    let target = base.join("nekooffice");
    std::fs::write(target.join("future-settings.json"), b"keep-me").expect("future file");
    let record_before = std::fs::read(target.join(".nekooffice-root")).expect("record before");
    let base_path = base_string(&base);
    let probe = Arc::new(ScriptedProbe::new(new_only_script()));
    let port = FakeVerifiedRootPort::new(
        Vec::new(),
        vec![CallStep::Immediate(Reply::Real)],
        Vec::new(),
    );
    let mut app = start_headless(app_props(
        plan_for_base(&base_path),
        &probe,
        port_arc(&port),
    ))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_status(&mut app, "dev.nekowite.app", "absent")?;
    wait_status(&mut app, "nekooffice.migration", "absent")?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_present(&mut app, VERIFY_ACTION)?;
    assert_eq!(
        view_text(&app, VERIFY_ACTION),
        "Verify and use data folder…"
    );
    assert!(!app.screen().matches(CREATE_ACTION)?);
    assert!(app.screen().matches("id:observe-existing-root")?);

    app.press(VERIFY_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    wait_text(&mut app, CONFIRM_TITLE, VERIFY_TITLE_TEXT)?;
    wait_text(&mut app, CONFIRM_IMPACT, VERIFY_IMPACT_TEXT)?;
    wait_text(&mut app, CONFIRM_ACTION, "Verify and use")?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "authorized")?;
    wait_text(&mut app, RESULT_MESSAGE, READY_TEXT)?;
    wait_present(&mut app, READY_PANEL)?;
    wait_text(&mut app, READY_STATUS, READY_TEXT)?;
    wait_present(&mut app, RECHECK)?;
    assert!(port.wait_verifies(1, Duration::from_secs(5)));
    assert_eq!(port.verifies().len(), 1);
    assert_eq!(port.creates().len(), 0);
    assert_eq!(
        port.verifies()[0].target,
        OsString::from(format!("{base_path}/nekooffice"))
    );
    assert_eq!(port.verifies()[0].generation, 1);

    assert_eq!(
        std::fs::read(target.join("future-settings.json")).expect("future"),
        b"keep-me"
    );
    assert_eq!(
        std::fs::read(target.join(".nekooffice-root")).expect("record"),
        record_before
    );
    let mut names: Vec<_> = std::fs::read_dir(&target)
        .expect("target entries")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            OsString::from(".nekooffice-root"),
            OsString::from("future-settings.json")
        ]
    );
    Ok(())
}

#[test]
fn recheck_disables_button_keeps_current_then_invalidates_and_hides_ready() -> Result<(), String> {
    let base = fresh_base("recheck-flow");
    let base_path = base_string(&base);
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let gate = VerifiedGate::new();
    let _release = VerifiedReleaseOnDrop(gate.clone());
    let port = FakeVerifiedRootPort::new(
        vec![CallStep::Immediate(Reply::Real)],
        Vec::new(),
        vec![
            CheckStep::Blocked {
                gate: gate.clone(),
                reply: CheckReply::Current,
            },
            CheckStep::Immediate(CheckReply::Stale),
        ],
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
    wait_present(&mut app, READY_PANEL)?;
    wait_present(&mut app, RECHECK)?;
    assert!(app.screen().enabled(RECHECK)?);
    app.press(RECHECK)?;
    assert!(port.wait_checks(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    wait_until(
        &mut app,
        |app| !app.screen().enabled(RECHECK).unwrap_or(true),
        "root-recheck disabled while running",
    )?;
    assert!(app.screen().matches(READY_PANEL)?);
    assert!(app.screen().matches(RESULT_PANEL)?);
    assert_eq!(view_text(&app, READY_STATUS), READY_TEXT);
    gate.release();
    wait_until(
        &mut app,
        |app| app.screen().enabled(RECHECK).unwrap_or(false),
        "root-recheck re-enabled",
    )?;
    assert!(app.screen().matches(READY_PANEL)?);
    assert!(app.screen().matches(RESULT_PANEL)?);
    assert!(!app.screen().matches(INVALID_PANEL)?);

    app.press(RECHECK)?;
    assert!(port.wait_checks(2, Duration::from_secs(5)));
    wait_present(&mut app, INVALID_PANEL)?;
    wait_text(&mut app, INVALID_STATUS, INVALID_TEXT)?;
    assert!(!app.screen().matches(READY_PANEL)?);
    assert!(!app.screen().matches(RECHECK)?);
    assert!(!app.screen().matches(RESULT_PANEL)?);
    Ok(())
}

#[test]
fn stale_recheck_with_existing_snapshot_requires_fresh_check_before_actions() -> Result<(), String>
{
    let base = fresh_base("stale-snapshot");
    let base_path = base_string(&base);
    let mut script = all_absent_script();
    script.extend(new_only_script());
    script.extend(new_only_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeVerifiedRootPort::new(
        vec![CallStep::Immediate(Reply::Real)],
        vec![CallStep::Immediate(Reply::Real)],
        vec![CheckStep::Immediate(CheckReply::Stale)],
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
    wait_present(&mut app, "id:page-home")?;

    // Reopening Check builds a fresh new-only snapshot while the authorized
    // root still owns the session; verify is not offered yet.
    open_panel(&mut app)?;
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_summary(&mut app, NEW_LOCATION_SUMMARY)?;
    wait_present(&mut app, READY_PANEL)?;
    assert!(!present(&app, VERIFY_ACTION));
    assert!(!present(&app, CREATE_ACTION));

    app.press(RECHECK)?;
    assert!(port.wait_checks(1, Duration::from_secs(5)));
    wait_present(&mut app, INVALID_PANEL)?;
    wait_text(&mut app, INVALID_STATUS, INVALID_TEXT)?;
    assert!(!present(&app, READY_PANEL));
    assert!(!present(&app, RECHECK));
    assert!(!present(&app, VERIFY_ACTION));
    assert!(!present(&app, CREATE_ACTION));
    assert!(!present(&app, RESULT_PANEL));
    let snapshot_cleared = !port.creates().is_empty() && port.verifies().is_empty();
    assert!(snapshot_cleared);

    // Only a fresh Check clears the stale snapshot/invalid state and offers a
    // new authorization with the next generation.
    app.press("id:data-location-retry")?;
    wait_present(&mut app, VERIFY_ACTION)?;
    wait_absent(&mut app, INVALID_PANEL)?;
    assert!(!present(&app, READY_PANEL));
    assert!(!present(&app, RECHECK));
    app.press(VERIFY_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "authorized")?;
    wait_present(&mut app, READY_PANEL)?;
    assert!(!present(&app, INVALID_PANEL));
    assert!(port.wait_verifies(1, Duration::from_secs(5)));
    assert_eq!(port.verifies()[0].generation, 2);
    Ok(())
}

#[test]
fn root_targets_escape_non_utf8_bytes_in_confirm_and_ready_panels() -> Result<(), String> {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    let parent = fresh_base("escape-parent");
    let mut raw = parent.as_os_str().as_bytes().to_vec();
    raw.extend_from_slice(b"/weird-\xFF\xFE");
    let base = PathBuf::from(OsString::from_vec(raw));
    std::fs::create_dir(&base).expect("raw base");
    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).expect("raw mode");
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(base.as_os_str().to_os_string()),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    let probe = Arc::new(ScriptedProbe::new(all_absent_script()));
    let port = FakeVerifiedRootPort::new(
        vec![CallStep::Immediate(Reply::Real)],
        Vec::new(),
        Vec::new(),
    );
    let mut app = start_headless(app_props(plan, &probe, port_arc(&port)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_all_statuses(&mut app, "absent")?;
    wait_present(&mut app, CREATE_ACTION)?;
    app.press(CREATE_ACTION)?;
    wait_present(&mut app, CONFIRM_PANEL)?;
    let confirm_target = view_text(&app, CONFIRM_TARGET);
    assert!(
        confirm_target.contains("\\xFF\\xFE") && confirm_target.ends_with("/nekooffice"),
        "confirm target must escape invalid raw bytes: {confirm_target:?}"
    );
    app.press(CONFIRM_ACTION)?;
    wait_present(&mut app, RESULT_PANEL)?;
    wait_text(&mut app, RESULT_KIND, "authorized")?;
    wait_present(&mut app, READY_PANEL)?;
    let ready_target = view_text(&app, READY_TARGET);
    assert_eq!(ready_target, confirm_target);
    assert!(!ready_target.contains('\u{FFFD}'));
    Ok(())
}
