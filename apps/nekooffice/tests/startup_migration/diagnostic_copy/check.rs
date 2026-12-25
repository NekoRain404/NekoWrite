use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_migration::escape_inventory_display;
use nsh_core::clipboard::{ClipboardBackend, MemoryClipboard};
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::Arc;

#[test]
fn default_requested_check_copy_reports_requested_and_writes_exact_report() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    assert_eq!(view_text(&app, CHECK_COPY), CHECK_COPY_TEXT);
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    assert_eq!(
        app.screen().clipboard(),
        Some(expected_legacy_report().as_str())
    );
    assert!(!app.screen().matches(PENDING)?);
    assert!(!app.screen().matches(ERROR)?);
    assert_eq!(app.screen().count(STATUS)?, 1);
    assert!(app.screen().enabled(CHECK_COPY)?);
    Ok(())
}

#[test]
fn check_copy_action_waits_for_completion_and_config_failure_is_copyable() -> Result<(), String> {
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(vec![ScriptedCall::Blocked {
        gate: gate.clone(),
        outcome: Outcome::Present,
    }]));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.settle();
    wait_summary(&mut app, CHECKING_SUMMARY)?;
    assert!(!app.screen().matches(CHECK_COPY)?);
    gate.release();
    wait_status(&mut app, "nekooffice", "present-unverified")?;
    wait_present(&mut app, CHECK_COPY)?;

    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from("relative\nxdg")),
        home: None,
    });
    let probe = Arc::new(ScriptedProbe::new(Vec::new()));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    app.wait_for("id:data-location-config-failed")?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    let expected = "NekoOffice data location check (read-only)\nSummary: Cannot determine migration status. Nothing was changed.\nWarnings:\n- Ignored relative XDG_DATA_HOME (relative\\x0Axdg); using HOME/.local/share.\nChecked entries:\n- Data location configuration\n  Path: \n  Status: failed\n  Detail: HOME is not set\nReport boundary: Read-only report; no location was selected, verified, created, or migrated.\n";
    assert_eq!(app.screen().clipboard(), Some(expected));
    assert_eq!(probe.calls(), 0);
    Ok(())
}

#[test]
fn dynamic_probe_detail_is_escaped_once_without_breaking_report_lines() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Error(
            "bad\nReport boundary: injected\\tail".to_owned(),
        )),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_status(&mut app, "dev.nekowite.app", "failed")?;
    wait_summary(&mut app, INDETERMINATE_SUMMARY)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    let report = app.screen().clipboard().expect("clipboard report");
    assert!(report.contains("  Detail: bad\\x0AReport boundary: injected\\\\tail\n"));
    assert!(!report.contains("\\\\x0A"), "must escape once");
    assert_eq!(report.lines().count(), 18);
    assert_eq!(
        report.matches("Report boundary:").count(),
        2,
        "injected boundary stays inside the Detail line"
    );
    assert!(report.ends_with(
        "Report boundary: Read-only report; no location was selected, verified, created, or migrated.\n"
    ));
    Ok(())
}

#[test]
fn special_paths_escape_once_without_raw_controls() -> Result<(), String> {
    let base = b"/tmp/nko-\n\r\x1b-\xE2\x80\xAE-\xFF-\\end";
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from_vec(base.to_vec())),
        home: None,
    });
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let mut app = start_headless(AppProps::new(plan, probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    let report = app.screen().clipboard().expect("clipboard report");
    let mut target_path = base.to_vec();
    target_path.extend_from_slice(b"/dev.nekowite.app");
    let expected = escape_inventory_display(std::ffi::OsStr::from_bytes(&target_path));
    assert!(report.contains(&format!("  Path: {expected}\n")));
    assert!(!report.contains("\\\\x0A"));
    assert!(!report.contains('\r') && !report.contains('\u{1B}'));
    assert!(!report.contains('\u{202E}') && !report.contains('\u{FFFD}'));

    Ok(())
}

#[test]
fn memory_clipboard_reports_written_and_backend_holds_exact_report() -> Result<(), String> {
    let memory = Arc::new(MemoryClipboard::new(None));
    let clipboard: Arc<dyn ClipboardBackend> = memory.clone();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let mut app = start_with_clipboard(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Some(clipboard),
    )?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, WRITTEN_TEXT)?;
    assert_eq!(
        memory.text().as_deref(),
        Some(expected_legacy_report().as_str())
    );
    assert!(!app.screen().matches(PENDING)?);
    assert!(!app.screen().matches(ERROR)?);
    Ok(())
}

#[test]
fn repeated_copy_replaces_old_feedback_and_counts_one_write_per_copy() -> Result<(), String> {
    let counting = Arc::new(CountingClipboard::new());
    let clipboard: Arc<dyn ClipboardBackend> = counting.clone();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let mut app = start_with_clipboard(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Some(clipboard),
    )?;
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, STATUS, WRITTEN_TEXT)?;
    assert_eq!(counting.writes(), 1);
    assert_eq!(app.screen().count(STATUS)?, 1);
    app.press(CHECK_COPY)?;
    wait_until(
        &mut app,
        |_| counting.writes() == 2,
        "second explicit copy write",
    )?;
    assert_eq!(app.screen().count(STATUS)?, 1);
    assert_eq!(
        counting.text().as_deref(),
        Some(expected_legacy_report().as_str())
    );
    Ok(())
}

#[test]
fn capability_denied_reports_failed_and_keeps_clipboard_untouched() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let root = nekooffice_app::startup_migration::app_root(
        AppProps::new(valid_plan(), probe_arc(&probe))
            .with_system_locale_port(Arc::new(FixedEnglish)),
    )
    .capabilities_json("{\"clipboard\":false}");
    let mut app = headless_with_root_idiom(root, None, Idiom::Terminal)?;
    app.set_clipboard(Some("keep-me".to_owned()));
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, ERROR, FAILED_TEXT)?;
    assert_eq!(app.screen().clipboard(), Some("keep-me"));
    assert!(!app.screen().matches(PENDING)?);
    assert!(!app.screen().matches(STATUS)?);
    assert!(app.screen().enabled(CHECK_COPY)?);
    Ok(())
}

#[test]
fn ticket_exhaustion_reports_error_without_clipboard_or_pending() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let props =
        AppProps::new(valid_plan(), probe_arc(&probe)).with_migration_intent_ticket_seed(u64::MAX);
    let mut app = start_headless(props)?;
    app.set_clipboard(Some("sentinel".to_owned()));
    app.wait_for("id:page-home")?;
    open_check_legacy(&mut app)?;
    wait_present(&mut app, CHECK_COPY)?;
    app.press(CHECK_COPY)?;
    wait_text(&mut app, ERROR, TICKET_EXHAUSTED_TEXT)?;
    assert_eq!(app.screen().clipboard(), Some("sentinel"));
    assert!(!app.screen().matches(PENDING)?);
    assert!(!app.screen().matches(STATUS)?);
    assert!(app.screen().enabled(CHECK_COPY)?);
    Ok(())
}
