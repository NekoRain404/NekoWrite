use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_migration::escape_inventory_display;
use nekooffice_migration::migration_intent::MarkerSlotFailure;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

fn open_outcome(
    plan: nekooffice_migration::StartupPlan,
    inspect: InspectStep,
) -> Result<(Headless, Arc<FakeSlot>), String> {
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let port = FakeSlot::new(vec![inspect]);
    let mut app = start_headless(props(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_present(&mut app, PANEL)?;
    Ok((app, port))
}

#[test]
fn matches_current_and_different_show_exact_copy_and_record_fields() -> Result<(), String> {
    let plan = current_plan();
    let source = "/tmp/nko-reconciliation-app-xdg/dev.nekowite.app";
    let target = "/tmp/nko-reconciliation-app-xdg/nekooffice";
    let marker = "/tmp/nko-reconciliation-app-xdg/nekooffice.migration";
    let (mut app, port) = open_outcome(
        plan.clone(),
        InspectStep::Result(present_bytes(record_bytes_for(&plan))),
    )?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    assert_eq!(view_text(&app, TITLE), TITLE_TEXT);
    assert_eq!(view_text(&app, NOTE), NOTE_TEXT);
    assert_eq!(
        view_text(&app, CURRENT_SOURCE_LABEL),
        CURRENT_SOURCE_LABEL_TEXT
    );
    assert_eq!(view_text(&app, CURRENT_SOURCE), source);
    assert_eq!(
        view_text(&app, CURRENT_TARGET_LABEL),
        CURRENT_TARGET_LABEL_TEXT
    );
    assert_eq!(view_text(&app, CURRENT_TARGET), target);
    assert_eq!(view_text(&app, MARKER_LABEL), MARKER_LABEL_TEXT);
    assert_eq!(view_text(&app, MARKER_PATH), marker);
    assert_eq!(view_text(&app, STATUS), MATCHES_CURRENT_TEXT);
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    assert!(!app.screen().matches(RUNNING_CLOSE)?);
    assert_eq!(
        view_text(&app, RECORD_SOURCE_LABEL),
        RECORD_SOURCE_LABEL_TEXT
    );
    assert_eq!(view_text(&app, RECORD_SOURCE), source);
    assert_eq!(
        view_text(&app, RECORD_TARGET_LABEL),
        RECORD_TARGET_LABEL_TEXT
    );
    assert_eq!(view_text(&app, RECORD_TARGET), target);
    assert_eq!(view_text(&app, RECORD_FORMAT), RECORD_FORMAT_TEXT);
    assert_eq!(
        view_text(&app, RECORD_CONFIRMATION),
        RECORD_CONFIRMATION_TEXT
    );
    assert_eq!(view_text(&app, RECHECK), RECHECK_TEXT);
    assert_eq!(view_text(&app, CLOSE), CLOSE_TEXT);
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 1);

    let (mut app, port) = open_outcome(
        current_plan(),
        InspectStep::Result(present_bytes(record_bytes_for(&other_plan()))),
    )?;
    wait_outcome(&mut app, DIFFERENT_TEXT)?;
    assert_eq!(view_text(&app, CURRENT_SOURCE), source);
    assert_eq!(view_text(&app, CURRENT_TARGET), target);
    assert_eq!(
        view_text(&app, RECORD_SOURCE),
        "/tmp/nko-reconciliation-other-xdg/dev.nekowite.app"
    );
    assert_eq!(
        view_text(&app, RECORD_TARGET),
        "/tmp/nko-reconciliation-other-xdg/nekooffice"
    );
    assert_eq!(view_text(&app, RECORD_FORMAT), RECORD_FORMAT_TEXT);
    assert_eq!(
        view_text(&app, RECORD_CONFIRMATION),
        RECORD_CONFIRMATION_TEXT
    );
    assert!(!DIFFERENT_TEXT.contains("valid"));
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 1);
    Ok(())
}

#[test]
fn invalid_record_marker_absent_and_eight_slot_failures_have_exact_copy_without_records()
-> Result<(), String> {
    let cases: [(InspectResult, &str); 10] = [
        (present_bytes(b"not-a-record".to_vec()), INVALID_RECORD_TEXT),
        (absent_outcome(), MARKER_ABSENT_TEXT),
        (
            failed_outcome(MarkerSlotFailure::BaseMissing),
            SLOT_BASE_MISSING_TEXT,
        ),
        (
            failed_outcome(MarkerSlotFailure::BaseNotDirectory),
            SLOT_BASE_NOT_DIRECTORY_TEXT,
        ),
        (
            failed_outcome(MarkerSlotFailure::UnsafePath),
            SLOT_UNSAFE_PATH_TEXT,
        ),
        (
            failed_outcome(MarkerSlotFailure::NotRegular),
            SLOT_NOT_REGULAR_TEXT,
        ),
        (
            failed_outcome(MarkerSlotFailure::Oversized),
            SLOT_OVERSIZED_TEXT,
        ),
        (
            failed_outcome(MarkerSlotFailure::PermissionDenied),
            SLOT_PERMISSION_DENIED_TEXT,
        ),
        (
            failed_outcome(MarkerSlotFailure::Unsupported),
            SLOT_UNSUPPORTED_TEXT,
        ),
        (
            failed_outcome(MarkerSlotFailure::Unavailable),
            SLOT_UNAVAILABLE_TEXT,
        ),
    ];
    for (outcome, expected) in cases {
        let (mut app, port) = open_outcome(current_plan(), InspectStep::Result(outcome))?;
        wait_outcome(&mut app, expected)?;
        assert_eq!(view_text(&app, TITLE), TITLE_TEXT);
        assert_eq!(view_text(&app, NOTE), NOTE_TEXT);
        assert_eq!(
            view_text(&app, CURRENT_SOURCE_LABEL),
            CURRENT_SOURCE_LABEL_TEXT
        );
        assert_eq!(
            view_text(&app, CURRENT_SOURCE),
            "/tmp/nko-reconciliation-app-xdg/dev.nekowite.app"
        );
        assert_eq!(
            view_text(&app, CURRENT_TARGET_LABEL),
            CURRENT_TARGET_LABEL_TEXT
        );
        assert_eq!(
            view_text(&app, CURRENT_TARGET),
            "/tmp/nko-reconciliation-app-xdg/nekooffice"
        );
        assert_eq!(view_text(&app, MARKER_LABEL), MARKER_LABEL_TEXT);
        assert_eq!(
            view_text(&app, MARKER_PATH),
            "/tmp/nko-reconciliation-app-xdg/nekooffice.migration"
        );
        assert!(!app.screen().matches(RUNNING_PANEL)?);
        assert_no_record_fields(&app)?;
        assert_eq!(view_text(&app, RECHECK), RECHECK_TEXT);
        assert_eq!(view_text(&app, CLOSE), CLOSE_TEXT);
        assert_eq!(port.bind_count(), 0);
        assert_eq!(port.inspect_count(), 1);
    }
    Ok(())
}

#[test]
fn worker_panic_maps_to_worker_failed_and_releases_lease() -> Result<(), String> {
    let mut probe_script = marker_present_script();
    probe_script.extend(marker_present_script());
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let port = FakeSlot::new(vec![InspectStep::Panic]);
    let mut app = start_headless(props(current_plan(), &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_outcome(&mut app, WORKER_FAILED_TEXT)?;
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    assert_no_record_fields(&app)?;
    assert_eq!(port.bind_count(), 0);
    assert_eq!(port.inspect_count(), 1);
    app.press(CLOSE)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(PANEL)?);
    open_review_ready(&mut app)?;
    assert_eq!(probe.calls(), 6, "worker panic releases the shared lease");
    assert_eq!(port.inspect_count(), 1);
    Ok(())
}

#[test]
fn default_unavailable_marker_port_fails_closed_with_slot_unavailable() -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let mut app = start_headless(AppProps::new(current_plan(), probe_arc(&probe)))?;
    app.wait_for("id:page-home")?;
    open_review_ready(&mut app)?;
    app.press(ACTION)?;
    wait_outcome(&mut app, SLOT_UNAVAILABLE_TEXT)?;
    assert_no_record_fields(&app)?;
    assert!(!app.screen().matches(RUNNING_PANEL)?);
    assert_eq!(view_text(&app, RECHECK), RECHECK_TEXT);
    assert_eq!(view_text(&app, CLOSE), CLOSE_TEXT);
    Ok(())
}

#[test]
fn current_and_record_paths_escape_raw_bytes_and_raw_stays_in_binding() -> Result<(), String> {
    let raw_base = b"/tmp/nko-reconciliation-raw-\xFF-\n-\xE2\x80\xAE".to_vec();
    let plan = plan_for_raw(&raw_base);
    let mut source_raw = raw_base.clone();
    source_raw.extend_from_slice(b"/dev.nekowite.app");
    let mut target_raw = raw_base.clone();
    target_raw.extend_from_slice(b"/nekooffice");
    let mut marker_raw = raw_base.clone();
    marker_raw.extend_from_slice(b"/nekooffice.migration");
    let source_display = escape_inventory_display(OsStr::from_bytes(&source_raw));
    let target_display = escape_inventory_display(OsStr::from_bytes(&target_raw));
    let marker_display = escape_inventory_display(OsStr::from_bytes(&marker_raw));
    for display in [&source_display, &target_display, &marker_display] {
        assert!(display.contains("\\xFF"), "{display}");
        assert!(display.contains("\\x0A"), "{display}");
        assert!(display.contains("\\u{202E}"), "{display}");
    }
    let record = record_bytes_for(&plan);
    assert!(record.contains(&0xFF), "raw record keeps raw bytes");
    assert!(
        !record.windows(4).any(|window| window == b"\\xFF"),
        "record must not store escaped display text"
    );
    let (mut app, port) = open_outcome(plan, InspectStep::Result(present_bytes(record)))?;
    wait_outcome(&mut app, MATCHES_CURRENT_TEXT)?;
    assert_eq!(view_text(&app, CURRENT_SOURCE), source_display);
    assert_eq!(view_text(&app, CURRENT_TARGET), target_display);
    assert_eq!(view_text(&app, MARKER_PATH), marker_display);
    assert_eq!(view_text(&app, RECORD_SOURCE), source_display);
    assert_eq!(view_text(&app, RECORD_TARGET), target_display);
    assert_eq!(port.inspect_bases(), vec![raw_base]);
    assert_eq!(port.bind_count(), 0);
    Ok(())
}
