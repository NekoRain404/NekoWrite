use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_migration::RootInventoryFailure;

fn assert_failure_copy(
    name: &str,
    failure: RootInventoryFailure,
    body: &str,
    expect_retry: bool,
) -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Failure(failure))]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    let expected = error_text(body);
    wait_error(&mut app, &expected)?;
    assert_eq!(view_text(&app, PREVIEW_ERROR), expected, "{name}");
    assert!(!app.screen().matches("id:data-location-panel")?);
    assert_eq!(
        app.screen().matches(PREVIEW_RETRY)?,
        expect_retry,
        "{name}: Retry visibility"
    );
    assert!(app.screen().matches(PREVIEW_CANCEL)?);
    assert!(app.screen().matches(PREVIEW_CLOSE)?);
    assert!(!app.screen().matches(PREVIEW_COUNT)?);
    assert!(!app.screen().matches(PREVIEW_ENTRIES)?);
    assert_eq!(port.calls(), 1, "{name}: one port call");
    assert!(!expected.contains("Nothing was changed."));
    Ok(())
}

#[test]
fn six_port_failures_map_to_exact_copy_with_frozen_retry_visibility() -> Result<(), String> {
    assert_failure_copy(
        "permission denied",
        RootInventoryFailure::PermissionDenied,
        "The legacy folder could not be read: permission denied.",
        true,
    )?;
    assert_failure_copy(
        "unavailable",
        RootInventoryFailure::Unavailable,
        "The legacy folder could not be read because of an operating-system error.",
        true,
    )?;
    assert_failure_copy(
        "root missing",
        RootInventoryFailure::RootMissing,
        "The legacy folder no longer exists. Re-run Check data locations.",
        false,
    )?;
    assert_failure_copy(
        "root not directory",
        RootInventoryFailure::RootNotDirectory,
        "The legacy path is not a directory.",
        false,
    )?;
    assert_failure_copy(
        "unsafe path",
        RootInventoryFailure::UnsafePath,
        "The legacy path is a symlink or contains a symlink; it was not followed.",
        false,
    )?;
    assert_failure_copy(
        "unsupported",
        RootInventoryFailure::Unsupported,
        "The required safe read-only directory open is not supported here; no fallback was attempted.",
        false,
    )?;
    Ok(())
}

#[test]
fn worker_panic_maps_to_stopped_copy_shows_retry_and_releases_the_lease() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![
        Step::Immediate(Reply::Panic),
        Step::Immediate(Reply::Listing(listing(vec![regular(b"ok", 3)], None))),
    ]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    let expected = error_text("The preview worker stopped unexpectedly.");
    wait_error(&mut app, &expected)?;
    assert!(app.screen().matches(PREVIEW_RETRY)?);
    assert_eq!(port.calls(), 1);
    app.press(PREVIEW_RETRY)?;
    wait_until(
        &mut app,
        |app| view_text(app, PREVIEW_COUNT) == "Top-level entries listed: 1",
        "success after panic retry",
    )?;
    assert_eq!(port.calls(), 2, "panic must release the shared lease");
    assert_eq!(probe.calls(), 3, "retry never reruns the check");
    Ok(())
}

#[test]
fn malformed_listing_maps_to_malformed_copy_and_retry_recovers() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![
        Step::Immediate(Reply::Listing(malformed_listing())),
        Step::Immediate(Reply::Listing(listing(Vec::new(), None))),
    ]);
    let mut app = start_headless(props_with_port(valid_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    let expected = error_text("The preview result was malformed and was rejected.");
    wait_error(&mut app, &expected)?;
    assert!(app.screen().matches(PREVIEW_RETRY)?);
    assert_eq!(port.calls(), 1);
    app.press(PREVIEW_RETRY)?;
    wait_until(
        &mut app,
        |app| view_text(app, PREVIEW_COUNT) == "Top-level entries listed: 0",
        "retry after malformed result",
    )?;
    assert_eq!(port.calls(), 2);
    assert_eq!(probe.calls(), 3);
    Ok(())
}

#[test]
fn ticket_overflow_fails_closed_with_exact_copy_no_retry_and_zero_port_calls() -> Result<(), String>
{
    let mut script = legacy_script();
    script.extend(legacy_script());
    let probe = Arc::new(ScriptedProbe::new(script));
    let port = FakeRootInventoryPort::new(Vec::new());
    let props = props_with_ticket_seed(valid_plan(), &probe, u64::MAX, &port);
    let mut app = start_headless(props)?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    let expected =
        error_text("Could not start the preview because the in-memory ticket is exhausted.");
    wait_error(&mut app, &expected)?;
    assert!(!app.screen().matches(PREVIEW_RETRY)?);
    assert!(app.screen().matches(PREVIEW_CANCEL)?);
    assert!(app.screen().matches(PREVIEW_CLOSE)?);
    assert_eq!(port.calls(), 0, "ticket overflow never calls the port");
    assert_eq!(probe.calls(), 3);

    // Cancel invalidates and returns home; the failed start released the
    // lease, so a fresh legacy check offers the action again.
    app.press(PREVIEW_CANCEL)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    open_legacy_check(&mut app)?;
    assert_eq!(probe.calls(), 6);
    assert_eq!(port.calls(), 0);
    Ok(())
}

#[test]
fn default_unavailable_port_reports_unavailable_error_not_empty_success() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let mut app = start_headless(AppProps::new(valid_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_legacy_check(&mut app)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    let expected =
        error_text("The legacy folder could not be read because of an operating-system error.");
    wait_error(&mut app, &expected)?;
    assert!(!app.screen().matches(PREVIEW_COUNT)?);
    assert!(!app.screen().matches(PREVIEW_EMPTY)?);
    assert!(app.screen().matches(PREVIEW_RETRY)?);
    assert_eq!(probe.calls(), 3);
    Ok(())
}
