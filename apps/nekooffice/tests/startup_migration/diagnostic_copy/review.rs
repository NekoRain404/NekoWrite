use super::super::*;
use super::support::*;
use super::wait_present;

use nekooffice_migration::migration_intent::{MarkerInspectOutcome, MarkerSlotFailure};
use std::sync::Arc;

const MATCHES_CURRENT_TEXT: &str = "The pending migration intent record is well-formed and references the locations checked in this review. This read-only review does not verify either location, does not make either root migratable or verified, and does not authorize migration. No migration has been performed.";
const DIFFERENT_TEXT: &str = "The pending migration intent record is well-formed but references different locations than the current checked locations. This read-only review does not verify either location or authorize migration. Do not migrate from it; reconciliation is still required.";
const INVALID_RECORD_TEXT: &str = "The pending migration intent record is invalid, unsupported, or damaged. No migration is authorized.";
const MARKER_ABSENT_TEXT: &str =
    "The pending migration intent marker no longer exists. Re-run Check data locations.";
const SLOT_PERMISSION_DENIED_TEXT: &str =
    "The pending migration intent marker could not be read: permission denied.";

fn props_with_review_port(probe: &Arc<ScriptedProbe>, port: &Arc<FakeMarkerSlotPort>) -> AppProps {
    AppProps::new(valid_plan(), probe_arc(probe)).with_marker_slot(port.clone())
}

fn review_report(
    status: &str,
    source: &str,
    target: &str,
    format: &str,
    confirmation: &str,
) -> String {
    format!(
        "NekoOffice pending migration intent review (read-only)\nCurrent legacy location: /tmp/nko129-app-xdg/dev.nekowite.app\nCurrent proposed location: /tmp/nko129-app-xdg/nekooffice\nMarker: /tmp/nko129-app-xdg/nekooffice.migration\nReview status: {status}\nRecorded legacy source: {source}\nRecorded proposed target: {target}\nRecord format: {format}\nConfirmation version: {confirmation}\nReport boundary: Read-only review; this report does not verify either location or authorize migration.\n"
    )
}

#[test]
fn review_copy_appears_only_in_outcome_and_copies_exact_matching_report() -> Result<(), String> {
    let plan = valid_plan();
    let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
    let gate = CallGate::new();
    let port = FakeMarkerSlotPort::new(vec![InspectStep::Blocked {
        gate: gate.clone(),
        outcome: present_marker(record_bytes_for_plan(&plan)),
    }]);
    let mut app = start_headless(props_with_review_port(&probe, &port))?;
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_status(&mut app, "nekooffice", "absent")?;
    wait_status(&mut app, "dev.nekowite.app", "present-unverified")?;
    wait_status(&mut app, "nekooffice.migration", "present-unverified")?;
    wait_summary(&mut app, RECONCILIATION_SUMMARY)?;
    assert!(!app.screen().matches(REVIEW_COPY)?);
    app.press(RECONCILIATION_ACTION)?;
    wait_present(&mut app, RECONCILIATION_RUNNING)?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert!(!app.screen().matches(REVIEW_COPY)?);
    gate.release();
    wait_present(&mut app, RECONCILIATION_OUTCOME)?;
    wait_present(&mut app, REVIEW_COPY)?;
    assert_eq!(view_text(&app, REVIEW_COPY), REVIEW_COPY_TEXT);
    assert!(!app.screen().matches(CHECK_COPY)?);
    app.press(REVIEW_COPY)?;
    wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
    let expected = review_report(
        MATCHES_CURRENT_TEXT,
        "/tmp/nko129-app-xdg/dev.nekowite.app",
        "/tmp/nko129-app-xdg/nekooffice",
        "pending_migration_intent schema 1",
        "nko129-record-migration-intent-v1",
    );
    assert_eq!(app.screen().clipboard(), Some(expected.as_str()));
    assert!(!app.screen().matches(PENDING)?);
    assert!(!app.screen().matches(ERROR)?);
    assert_eq!(app.screen().count(STATUS)?, 1);
    assert!(app.screen().enabled(REVIEW_COPY)?);
    Ok(())
}

#[test]
fn review_different_invalid_absent_and_slot_failure_use_not_shown_fields() -> Result<(), String> {
    let other_record = record_bytes_for_plan(&alternate_plan());
    let cases = [
        (
            "different",
            InspectStep::Immediate(present_marker(other_record.clone())),
            DIFFERENT_TEXT,
        ),
        (
            "invalid",
            InspectStep::Immediate(present_marker(b"not-a-record".to_vec())),
            INVALID_RECORD_TEXT,
        ),
        (
            "absent",
            InspectStep::Immediate(Ok(MarkerInspectOutcome::Absent)),
            MARKER_ABSENT_TEXT,
        ),
        (
            "slot-failure",
            InspectStep::Immediate(Err(MarkerSlotFailure::PermissionDenied)),
            SLOT_PERMISSION_DENIED_TEXT,
        ),
    ];
    for (name, step, message) in cases {
        let probe = Arc::new(ScriptedProbe::new(marker_present_script()));
        let port = FakeMarkerSlotPort::new(vec![step]);
        let mut app = start_headless(props_with_review_port(&probe, &port))?;
        app.wait_for("id:page-home")?;
        open_review_outcome(&mut app, None)?;
        app.press(REVIEW_COPY)?;
        wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
        let report = app.screen().clipboard().expect("review report");
        if name == "different" {
            let alternate_source = "/tmp/nko-other-base/dev.nekowite.app";
            let alternate_target = "/tmp/nko-other-base/nekooffice";
            let expected = review_report(
                message,
                alternate_source,
                alternate_target,
                "pending_migration_intent schema 1",
                "nko129-record-migration-intent-v1",
            );
            assert_eq!(report, expected, "{name}");
        } else {
            let expected =
                review_report(message, "not shown", "not shown", "not shown", "not shown");
            assert_eq!(report, expected, "{name}");
        }
    }
    Ok(())
}

#[test]
fn review_copy_resets_on_recheck_and_close_and_clipboard_is_not_rolled_back() -> Result<(), String>
{
    let plan = valid_plan();
    for action in ["id:reconciliation-recheck", "id:reconciliation-close"] {
        let mut script = marker_present_script();
        script.extend(all_absent_script());
        let probe = Arc::new(ScriptedProbe::new(script));
        let port = FakeMarkerSlotPort::new(vec![InspectStep::Immediate(present_marker(
            record_bytes_for_plan(&plan),
        ))]);
        let mut app = start_headless(props_with_review_port(&probe, &port))?;
        app.wait_for("id:page-home")?;
        open_review_outcome(&mut app, None)?;
        app.press(REVIEW_COPY)?;
        wait_text(&mut app, STATUS, REQUESTED_TEXT)?;
        let copied = app.screen().clipboard().expect("copied report").to_owned();
        app.press(action)?;
        if action == "id:reconciliation-recheck" {
            wait_present(&mut app, "id:data-location-panel")?;
            wait_all_statuses(&mut app, "absent")?;
            wait_summary(&mut app, CHECKED_ABSENT_SUMMARY)?;
        } else {
            app.wait_for("id:page-home")?;
            open_check_all_absent(&mut app)?;
        }
        assert!(
            !app.screen().matches(STATUS)?,
            "{action}: old status cleared"
        );
        assert!(!app.screen().matches(PENDING)?);
        assert!(!app.screen().matches(ERROR)?);
        assert_eq!(app.screen().clipboard(), Some(copied.as_str()));
        wait_present(&mut app, CHECK_COPY)?;
    }
    Ok(())
}
