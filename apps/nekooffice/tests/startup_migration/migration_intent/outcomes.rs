use super::super::*;
use super::support::*;

use nekooffice_migration::migration_intent::{MarkerSlotFailure, MigrationIntentOutcome};
use std::fs;
use std::os::unix::fs::PermissionsExt;

#[test]
fn eight_slot_failures_map_to_exact_copy_with_zero_write() -> Result<(), String> {
    let fixture = Fixture::new("slot-failures");
    let cases: [(MarkerSlotFailure, &str); 8] = [
        (
            MarkerSlotFailure::BaseMissing,
            "The marker location no longer exists. No marker was created by this attempt.",
        ),
        (
            MarkerSlotFailure::BaseNotDirectory,
            "The marker location is not a directory. No marker was created by this attempt.",
        ),
        (
            MarkerSlotFailure::UnsafePath,
            "The marker location is a symlink or contains a symlink; it was not followed. No marker was created by this attempt.",
        ),
        (
            MarkerSlotFailure::NotRegular,
            "The marker target could not be safely verified. No marker was created by this attempt.",
        ),
        (
            MarkerSlotFailure::Oversized,
            "The marker target could not be safely verified. No marker was created by this attempt.",
        ),
        (
            MarkerSlotFailure::PermissionDenied,
            "The marker location could not be opened: permission denied. No marker was created by this attempt.",
        ),
        (
            MarkerSlotFailure::Unsupported,
            "The required safe marker open is not supported here; no fallback was attempted. No marker was created by this attempt.",
        ),
        (
            MarkerSlotFailure::Unavailable,
            "The marker location could not be opened because of an operating-system error. No marker was created by this attempt.",
        ),
    ];
    for (index, (failure, expected)) in cases.into_iter().enumerate() {
        let base = fixture.base(&format!("base-{index}"));
        let plan = plan_for_base(&base);
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeMarkerSlotPort::new(vec![BindStep::Fail(failure)], Vec::new());
        let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_intent_confirm(&mut app)?;
        app.press(CONFIRM_BUTTON)?;
        wait_outcome(&mut app, NOT_RECORDED_TITLE, expected)?;
        assert_eq!(view_text(&app, OUTCOME_MESSAGE), expected, "{failure:?}");
        assert_eq!(port.bind_count(), 1, "{failure:?}");
        assert_eq!(port.inspect_count(), 0, "{failure:?}");
        assert_marker_absent(&base);
        assert_eq!(
            MigrationIntentOutcome::SlotUnavailable.title(),
            NOT_RECORDED_TITLE
        );
    }
    Ok(())
}

#[test]
fn not_published_other_maps_to_exact_copy_with_zero_write() -> Result<(), String> {
    let fixture = Fixture::new("not-published-other");
    let base = fixture.base("readonly");
    fs::set_permissions(&base, fs::Permissions::from_mode(0o555)).expect("readonly base");
    let plan = plan_for_base(&base);
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], Vec::new());
    let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
    app.wait_for("id:page-home")?;
    open_intent_confirm(&mut app)?;
    app.press(CONFIRM_BUTTON)?;
    wait_outcome(
        &mut app,
        NOT_RECORDED_TITLE,
        "The marker could not be recorded. This attempt did not create a marker.",
    )?;
    fs::set_permissions(&base, fs::Permissions::from_mode(0o755)).expect("restore base");
    assert_eq!(port.bind_count(), 1);
    assert_eq!(port.inspect_count(), 0);
    assert_marker_absent(&base);
    Ok(())
}

#[test]
fn already_exists_four_states_never_overwrite_or_claim_success() -> Result<(), String> {
    let fixture = Fixture::new("already-exists");
    let existing = b"preexisting-marker-bytes".to_vec();
    for case in [
        "matching",
        "different",
        "invalid",
        "inspect-failed",
        "inspect-absent",
    ] {
        let base = fixture.base(case);
        let plan = plan_for_base(&base);
        fs::write(marker_path(&base), &existing).expect("prewrite marker");
        let matching = encode_marker_record(&plan, 1, 2);
        let inspect = match case {
            "matching" => InspectStep::Outcome(present(matching)),
            "different" => InspectStep::Outcome(present(other_record_bytes("other"))),
            "invalid" => InspectStep::Outcome(present(b"not-a-record".to_vec())),
            "inspect-failed" => InspectStep::Outcome(failed(MarkerSlotFailure::Unavailable)),
            "inspect-absent" => InspectStep::Outcome(absent()),
            _ => unreachable!(),
        };
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], vec![inspect]);
        let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_intent_confirm(&mut app)?;
        app.press(CONFIRM_BUTTON)?;
        match case {
            "matching" => {
                wait_outcome(
                    &mut app,
                    "Migration intent already recorded",
                    "A matching pending migration intent marker already exists. Nothing was overwritten; reconciliation is required.",
                )?;
                assert!(!app.screen().matches(RECORDED_TITLE)?);
                assert_ne!(
                    MigrationIntentOutcome::ExistingMatching,
                    MigrationIntentOutcome::Recorded
                );
                assert!(!MigrationIntentOutcome::ExistingMatching.is_recorded());
            }
            "different" => {
                wait_outcome(
                    &mut app,
                    NOT_RECORDED_TITLE,
                    "A different pending migration intent marker already exists. Nothing was overwritten; reconciliation is required.",
                )?;
            }
            "invalid" => {
                wait_outcome(
                    &mut app,
                    NOT_RECORDED_TITLE,
                    "An existing pending migration intent marker is invalid, unsupported, or unreadable. Nothing was overwritten; reconciliation is required.",
                )?;
            }
            _ => {
                wait_outcome(
                    &mut app,
                    NOT_CONFIRMED_TITLE,
                    "The pending migration intent marker could not be confirmed. It may or may not exist. Do not retry blindly; re-check data locations and reconcile.",
                )?;
                let message = view_text(&app, OUTCOME_MESSAGE);
                assert_no_no_marker_claim(&message, case);
            }
        }
        assert_eq!(
            fs::read(marker_path(&base)).expect("existing marker remains"),
            existing,
            "{case}: must not overwrite"
        );
        assert_eq!(port.bind_count(), 1, "{case}");
        assert_eq!(port.inspect_count(), 1, "{case}");
        assert!(app.screen().matches(RECHECK)?);
        assert!(app.screen().matches(OUTCOME_CLOSE)?);
        assert!(!app.screen().matches("id:migration-intent-retry")?);
    }
    Ok(())
}

#[test]
fn post_commit_inspect_recorded_changed_and_unconfirmed() -> Result<(), String> {
    let fixture = Fixture::new("post-commit-inspect");
    for case in ["recorded", "changed", "failed", "absent"] {
        let base = fixture.base(case);
        let plan = plan_for_base(&base);
        let expected = encode_marker_record(&plan, 1, 2);
        let inspect = match case {
            "recorded" => InspectStep::Outcome(present(expected.clone())),
            "changed" => InspectStep::Outcome(present(other_record_bytes("changed"))),
            "failed" => InspectStep::Outcome(failed(MarkerSlotFailure::Unavailable)),
            "absent" => InspectStep::Outcome(absent()),
            _ => unreachable!(),
        };
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeMarkerSlotPort::new(vec![BindStep::Delegate], vec![inspect]);
        let mut app = start_headless(props_with_marker(plan, &probe, &port))?;
        app.wait_for("id:page-home")?;
        open_intent_confirm(&mut app)?;
        app.press(CONFIRM_BUTTON)?;
        match case {
            "recorded" => {
                wait_outcome(&mut app, RECORDED_TITLE, RECORDED_MESSAGE)?;
                assert!(MigrationIntentOutcome::Recorded.is_recorded());
            }
            "changed" => {
                wait_outcome(
                    &mut app,
                    NOT_CONFIRMED_TITLE,
                    "The pending migration intent marker changed after it was written. It was not confirmed. Re-check data locations and reconcile.",
                )?;
                let message = view_text(&app, OUTCOME_MESSAGE);
                assert_no_no_marker_claim(&message, "changed after write");
            }
            _ => {
                wait_outcome(
                    &mut app,
                    NOT_CONFIRMED_TITLE,
                    "The pending migration intent marker could not be confirmed. It may or may not exist. Do not retry blindly; re-check data locations and reconcile.",
                )?;
                let message = view_text(&app, OUTCOME_MESSAGE);
                assert_no_no_marker_claim(&message, case);
            }
        }
        assert_eq!(
            fs::read(marker_path(&base)).expect("committed marker remains"),
            expected,
            "{case}: the real create-only commit wrote the candidate"
        );
        assert_eq!(port.bind_count(), 1, "{case}");
        assert_eq!(port.inspect_count(), 1, "{case}");
    }
    Ok(())
}

#[test]
fn outcome_copy_matches_migration_single_source_for_slot_and_ticket_variants() {
    for (outcome, expected_title, expected_message) in [
        (
            MigrationIntentOutcome::Busy,
            NOT_RECORDED_TITLE,
            "The previous operation is still finishing; no marker was created. Retry after it returns.",
        ),
        (
            MigrationIntentOutcome::Stale,
            NOT_RECORDED_TITLE,
            "The checked data locations are no longer current; re-run Check data locations. No marker was created.",
        ),
        (
            MigrationIntentOutcome::MalformedResult,
            NOT_CONFIRMED_TITLE,
            "The marker result was malformed and was rejected. Re-check data locations and reconcile.",
        ),
        (
            MigrationIntentOutcome::EpochExhausted,
            NOT_RECORDED_TITLE,
            "Could not start recording because the in-memory ticket is exhausted. No marker was created.",
        ),
    ] {
        assert_eq!(outcome.title(), expected_title);
        assert_eq!(outcome.message(), expected_message);
        assert_eq!(outcome_variant_message(outcome), expected_message);
    }
}
