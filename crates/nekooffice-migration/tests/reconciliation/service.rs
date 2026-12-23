use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

use super::fixture::{
    FakeMarkerSlotPort, TEST_BASE, matching_record, pending_binding_for, pending_binding_for_raw,
    present_bytes, raw_record, raw_record_parts, record_for,
};
use nekooffice_migration::legacy_inventory::escape_inventory_display;
use nekooffice_migration::migration_intent::{
    MAX_MIGRATION_INTENT_PATH_BYTES, MIGRATION_INTENT_CONFIRMATION_VERSION, MarkerInspectOutcome,
    MarkerSlotFailure, MigrationIntentRecord,
};
use nekooffice_migration::reconciliation::{
    MigrationReviewOutcome, RecordedIntentSummary, inspect_pending_migration,
};

const CONFIRMATION: &[u8] = MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes();

fn run(
    binding: &nekooffice_migration::reconciliation::PendingMigrationBinding,
    response: Result<MarkerInspectOutcome, MarkerSlotFailure>,
) -> MigrationReviewOutcome {
    let port = FakeMarkerSlotPort::with_response(response);
    let outcome = inspect_pending_migration(binding, &port);
    let state = port.state();
    assert_eq!(state.inspect_calls, 1, "service must inspect exactly once");
    assert_eq!(state.bind_calls, 0, "service must never bind a commit port");
    assert_eq!(state.total_calls(), 1, "no other port method may run");
    assert_eq!(
        state.requests,
        vec![binding.slot_request().clone()],
        "service must use only the binding's slot request"
    );
    assert!(outcome.is_read_only());
    outcome
}

fn expect_matches(
    binding: &nekooffice_migration::reconciliation::PendingMigrationBinding,
    record: &[u8],
) -> RecordedIntentSummary {
    match run(binding, present_bytes(record.to_vec())) {
        MigrationReviewOutcome::MatchesCurrent(summary) => summary,
        other => panic!("expected MatchesCurrent, got {other:?}"),
    }
}

#[test]
fn matching_record_returns_escaped_summary_and_inspects_once() {
    let binding = pending_binding_for(TEST_BASE, 3, 7);
    let record = matching_record(&binding);
    let summary = expect_matches(&binding, &record);
    assert_eq!(
        summary.source_display(),
        "/fixture-root/nko129-pending-private/dev.nekowite.app"
    );
    assert_eq!(
        summary.target_display(),
        "/fixture-root/nko129-pending-private/nekooffice"
    );
    assert_eq!(summary.format(), "pending_migration_intent schema 1");
    assert_eq!(
        summary.confirmation_version(),
        "nko129-record-migration-intent-v1"
    );
    let debug = format!("{summary:?}");
    assert!(debug.contains("source_display_len"));
    assert!(debug.contains("target_display_len"));
    assert!(!debug.contains("fixture-root"));
    assert!(!debug.contains("nko129-pending-private"));
    assert!(!debug.contains("dev.nekowite.app"));
    let outcome_debug = format!("{:?}", MigrationReviewOutcome::MatchesCurrent(summary));
    assert!(outcome_debug.starts_with("MatchesCurrent("));
    assert!(!outcome_debug.contains("fixture-root"));
}

#[test]
fn different_record_returns_its_own_summary_and_either_field_mismatch_differs() {
    let binding = pending_binding_for(TEST_BASE, 3, 7);
    let other = record_for(b"/other/old/dev.nekowite.app", b"/other/new/nekooffice");
    let outcome = run(&binding, present_bytes(other));
    let MigrationReviewOutcome::Different(summary) = outcome else {
        panic!("expected Different");
    };
    assert_eq!(summary.source_display(), "/other/old/dev.nekowite.app");
    assert_eq!(summary.target_display(), "/other/new/nekooffice");
    assert_eq!(summary.format(), "pending_migration_intent schema 1");
    assert_eq!(
        summary.confirmation_version(),
        "nko129-record-migration-intent-v1"
    );

    let source_only = record_for(
        b"/other/old/dev.nekowite.app",
        binding.target_raw().as_bytes(),
    );
    assert!(matches!(
        run(&binding, present_bytes(source_only)),
        MigrationReviewOutcome::Different(_)
    ));
    let target_only = record_for(binding.source_raw().as_bytes(), b"/other/new/nekooffice");
    assert!(matches!(
        run(&binding, present_bytes(target_only)),
        MigrationReviewOutcome::Different(_)
    ));
}

#[test]
fn escapes_non_utf8_controls_and_bidi_in_record_display_without_leaking_raw() {
    let binding = pending_binding_for(TEST_BASE, 1, 1);
    let source_raw = b"/old/\xFF\x01\xE2\x80\xAE/dev.nekowite.app";
    let target_raw = b"/new/\xC2\x85\x7F/nekooffice";
    assert!(source_raw.starts_with(b"/"));
    let record = record_for(source_raw, target_raw);
    let outcome = run(&binding, present_bytes(record));
    let outcome_debug = format!("{outcome:?}");
    let MigrationReviewOutcome::Different(summary) = outcome else {
        panic!("expected Different");
    };
    assert_eq!(
        summary.source_display(),
        "/old/\\xFF\\x01\\u{202E}/dev.nekowite.app"
    );
    assert_eq!(summary.target_display(), "/new/\\u{0085}\\x7F/nekooffice");
    let source_display = summary.source_display();
    assert!(!source_display.contains('\u{202E}'));
    assert!(!source_display.contains('\u{0085}'));
    assert!(!source_display.contains('\u{FFFD}'));
    assert_eq!(
        summary.source_display(),
        escape_inventory_display(OsStr::from_bytes(source_raw))
    );
    assert_eq!(
        summary.target_display(),
        escape_inventory_display(OsStr::from_bytes(target_raw))
    );
    // Presentation differs from raw bytes; the binding comparison itself uses
    // the raw bytes, not the escaped display strings.
    assert_ne!(summary.source_display().as_bytes(), source_raw);
    assert_ne!(summary.target_display().as_bytes(), target_raw);
    let debug = format!("{summary:?} {outcome_debug}");
    assert!(!debug.contains("\\xFF"));
    assert!(!debug.contains("/old/"));
    assert!(!debug.contains("/new/"));
    assert!(!debug.contains('\u{202E}'));
}

#[test]
fn matches_current_with_non_utf8_control_and_bidi_raw_paths() {
    let base = b"/fixture-\xFF-\x01-\xE2\x80\xAE/secret";
    let binding = pending_binding_for_raw(base, 2, 4);
    let record = matching_record(&binding);
    let summary = expect_matches(&binding, &record);
    assert_eq!(
        summary.source_display(),
        "/fixture-\\xFF-\\x01-\\u{202E}/secret/dev.nekowite.app"
    );
    assert_eq!(
        summary.target_display(),
        "/fixture-\\xFF-\\x01-\\u{202E}/secret/nekooffice"
    );
    assert!(!summary.source_display().contains('\u{202E}'));
    assert!(!summary.target_display().contains('\u{202E}'));
    let debug = format!("{summary:?}");
    assert!(!debug.contains("fixture"));
    assert!(!debug.contains("secret"));
    assert!(!debug.contains("\\xFF"));
    // A one-byte raw difference is still raw inequality even though both
    // display escapes keep the same shape.
    let other_base_record = {
        let mut source = b"/fixture-\xFE-\x01-\xE2\x80\xAE/secret".to_vec();
        source.extend_from_slice(b"/dev.nekowite.app");
        let mut target = b"/fixture-\xFE-\x01-\xE2\x80\xAE/secret".to_vec();
        target.extend_from_slice(b"/nekooffice");
        record_for(&source, &target)
    };
    assert!(matches!(
        run(&binding, present_bytes(other_base_record)),
        MigrationReviewOutcome::Different(_)
    ));
}

#[test]
fn absent_marker_maps_to_marker_absent() {
    let binding = pending_binding_for(TEST_BASE, 1, 1);
    let outcome = run(&binding, Ok(MarkerInspectOutcome::Absent));
    assert_eq!(outcome, MigrationReviewOutcome::MarkerAbsent);
    assert_eq!(format!("{outcome:?}"), "MarkerAbsent");
}

#[test]
fn every_slot_failure_maps_one_to_one() {
    let binding = pending_binding_for(TEST_BASE, 1, 1);
    for (failure, expected) in [
        (
            MarkerSlotFailure::BaseMissing,
            MigrationReviewOutcome::SlotBaseMissing,
        ),
        (
            MarkerSlotFailure::BaseNotDirectory,
            MigrationReviewOutcome::SlotBaseNotDirectory,
        ),
        (
            MarkerSlotFailure::UnsafePath,
            MigrationReviewOutcome::SlotUnsafePath,
        ),
        (
            MarkerSlotFailure::NotRegular,
            MigrationReviewOutcome::SlotNotRegular,
        ),
        (
            MarkerSlotFailure::Oversized,
            MigrationReviewOutcome::SlotOversized,
        ),
        (
            MarkerSlotFailure::PermissionDenied,
            MigrationReviewOutcome::SlotPermissionDenied,
        ),
        (
            MarkerSlotFailure::Unsupported,
            MigrationReviewOutcome::SlotUnsupported,
        ),
        (
            MarkerSlotFailure::Unavailable,
            MigrationReviewOutcome::SlotUnavailable,
        ),
    ] {
        let outcome = run(&binding, Err(failure));
        assert_eq!(outcome, expected, "failure {failure:?}");
        assert!(!format!("{outcome:?}").contains("fixture"));
    }
}

#[test]
fn every_boundary_decode_error_maps_to_invalid_record() {
    let binding = pending_binding_for(TEST_BASE, 1, 1);
    let valid = matching_record(&binding);
    let path_4097 = format!("/{}", "a".repeat(MAX_MIGRATION_INTENT_PATH_BYTES));
    let mut invalid_magic = valid.clone();
    invalid_magic[0] ^= 0xFF;
    let mut trailing = valid.clone();
    trailing.push(0);
    let mut overflow_source_length = valid.clone();
    overflow_source_length[12..16].copy_from_slice(&u32::MAX.to_be_bytes());

    let too_long_confirmation = vec![b'x'; 129];
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("truncated", vec![b'X'; 11]),
        ("invalid_magic", invalid_magic),
        (
            "unsupported_schema",
            raw_record_parts(2, 1, 0, b"/source", b"/target", CONFIRMATION),
        ),
        (
            "unsupported_kind",
            raw_record_parts(1, 2, 0, b"/source", b"/target", CONFIRMATION),
        ),
        (
            "unsupported_flags",
            raw_record_parts(1, 1, 1, b"/source", b"/target", CONFIRMATION),
        ),
        ("empty_source", raw_record(b"", b"/target", CONFIRMATION)),
        (
            "source_too_long",
            raw_record(path_4097.as_bytes(), b"/target", CONFIRMATION),
        ),
        (
            "invalid_source",
            raw_record(b"relative/path", b"/target", CONFIRMATION),
        ),
        ("empty_target", raw_record(b"/source", b"", CONFIRMATION)),
        (
            "target_too_long",
            raw_record(b"/source", path_4097.as_bytes(), CONFIRMATION),
        ),
        (
            "invalid_target",
            raw_record(b"/source", b"/target/", CONFIRMATION),
        ),
        (
            "empty_confirmation",
            raw_record(b"/source", b"/target", b""),
        ),
        (
            "confirmation_too_long",
            raw_record(b"/source", b"/target", &too_long_confirmation),
        ),
        (
            "unsupported_confirmation",
            raw_record(b"/source", b"/target", b"nko129-record-migration-intent-v2"),
        ),
        (
            "source_equals_target",
            raw_record(b"/same", b"/same", CONFIRMATION),
        ),
        ("trailing_bytes", trailing),
    ];

    for (name, bytes) in cases {
        let outcome = run(&binding, present_bytes(bytes));
        assert_eq!(outcome, MigrationReviewOutcome::InvalidRecord, "{name}");
        assert_eq!(format!("{outcome:?}"), "InvalidRecord");
    }

    // Direct source-length overflow becomes SourceTooLong; the truly oversized
    // marker is rejected by MarkerFileBytes before the port can return it.
    let outcome = run(&binding, present_bytes(overflow_source_length));
    assert_eq!(outcome, MigrationReviewOutcome::InvalidRecord);
    assert!(MigrationIntentRecord::decode(&vec![0u8; 8345]).is_err());
    assert_eq!(
        format!("{:?}", MigrationReviewOutcome::Malformed),
        "Malformed"
    );
    assert!(MigrationReviewOutcome::Malformed.is_read_only());
}

#[test]
fn malformed_variant_is_explicit_and_read_only() {
    let outcome = MigrationReviewOutcome::Malformed;
    assert!(outcome.is_read_only());
    assert_eq!(format!("{outcome:?}"), "Malformed");
}
