//! Record decoding and current/different classification scenarios.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use nekooffice_migration::escape_inventory_display;
use nekooffice_migration::migration_intent::{
    MIGRATION_INTENT_CONFIRMATION_VERSION, MIGRATION_MARKER_LEAF, MigrationIntentBinding,
    MigrationIntentRecord,
};
use nekooffice_migration::reconciliation::MigrationReviewOutcome;
use nekooffice_migration::{CandidateStatus, PreflightSummary};

use super::support::*;

#[test]
fn legacy_only_matching_record_is_reported_with_escaped_paths_and_no_writes() {
    let fixture = Fixture::new("matching");
    // Raw bytes with backslash, newline, bidi control and invalid UTF-8 make
    // the display-escaping assertion non-trivial on a real path.
    let base_name = OsString::from_vec(b"base-\xFF-\\-\n-\xE2\x80\xAE".to_vec());
    let base = populate_base(fixture.root(), &base_name, true, false);
    let binding = legacy_only_binding(&base);

    let expected_source = [base.as_os_str().as_bytes(), b"/dev.nekowite.app".as_slice()].concat();
    let expected_target = [base.as_os_str().as_bytes(), b"/nekooffice".as_slice()].concat();
    let expected_marker = [
        base.as_os_str().as_bytes(),
        b"/nekooffice.migration".as_slice(),
    ]
    .concat();
    assert_eq!(binding.source_raw().as_bytes(), expected_source.as_slice());
    assert_eq!(binding.target_raw().as_bytes(), expected_target.as_slice());
    assert_eq!(binding.marker_raw().as_bytes(), expected_marker.as_slice());
    assert_eq!(binding.slot_request().base(), base.as_os_str());
    assert_eq!(binding.generation(), 7);
    assert_eq!(binding.epoch(), 11);

    // Cross-check our encoder against the existing production encoding path.
    let preflight = preflight_for_base(&base);
    let legacy_outcomes = checked_outcomes(
        CandidateStatus::Absent,
        CandidateStatus::PresentUnverified,
        CandidateStatus::Absent,
    );
    assert_eq!(
        preflight.summary(&legacy_outcomes),
        PreflightSummary::LegacyLocationNeedsMigrationReview
    );
    let protocol_binding =
        MigrationIntentBinding::from_checked_legacy(&preflight, &legacy_outcomes, 7, 11)
            .expect("legacy-only binding for encoding cross-check");
    let bytes = matching_record_bytes(&binding);
    assert_eq!(bytes, protocol_binding.record_bytes());

    let marker = marker_path(&base);
    fs::write(&marker, bytes.as_slice()).expect("write matching marker");
    let outcome = review_read_only(&fixture, &base, &marker, false, || review(&binding));
    assert!(outcome.is_read_only());
    let summary = expect_matches(outcome);
    let expected_source_display =
        escape_inventory_display(OsStr::from_bytes(expected_source.as_slice()));
    let expected_target_display =
        escape_inventory_display(OsStr::from_bytes(expected_target.as_slice()));
    assert_eq!(summary.source_display(), expected_source_display.as_str());
    assert_eq!(summary.target_display(), expected_target_display.as_str());
    assert_eq!(summary.format(), "pending_migration_intent schema 1");
    assert_eq!(
        summary.confirmation_version(),
        MIGRATION_INTENT_CONFIRMATION_VERSION
    );
    assert_eq!(
        summary.confirmation_version(),
        "nko129-record-migration-intent-v1"
    );
    assert!(summary.source_display().contains("\\xFF"));
    assert!(summary.source_display().contains("\\x0A"));
    assert!(summary.source_display().contains("\\u{202E}"));
    assert!(summary.source_display().contains("\\\\"));
    assert!(summary.source_display().ends_with("/dev.nekowite.app"));
    assert!(summary.target_display().ends_with("/nekooffice"));
    assert_eq!(fs::read(&marker).expect("marker unchanged"), bytes);
    assert_eq!(sorted_names(&base), {
        let mut expected = vec![
            OsString::from("dev.nekowite.app"),
            OsString::from("existing-intent.bin"),
            OsString::from("pending-open.bin"),
            OsString::from(MIGRATION_MARKER_LEAF),
        ];
        expected.sort();
        expected
    });
}

#[test]
fn new_only_checked_combination_also_reports_matches_current_read_only() {
    let fixture = Fixture::new("new-only-matching");
    let base = populate_base(fixture.root(), OsStr::new("base"), false, true);
    let binding = pending_binding(
        &base,
        CandidateStatus::PresentUnverified,
        CandidateStatus::Absent,
    );
    let bytes = matching_record_bytes(&binding);
    let marker = marker_path(&base);
    fs::write(&marker, bytes.as_slice()).expect("write matching marker");
    let outcome = review_read_only(&fixture, &base, &marker, true, || review(&binding));
    let summary = expect_matches(outcome);
    assert_eq!(
        summary.source_display(),
        escape_inventory_display(binding.source_raw())
    );
    assert_eq!(
        summary.target_display(),
        escape_inventory_display(binding.target_raw())
    );
    assert_eq!(summary.format(), "pending_migration_intent schema 1");
    assert_eq!(
        summary.confirmation_version(),
        MIGRATION_INTENT_CONFIRMATION_VERSION
    );
    assert_eq!(fs::read(&marker).expect("marker unchanged"), bytes);
    assert_legacy_root_absent(&base);
}

#[test]
fn different_valid_record_is_reported_with_escaped_recorded_paths_only() {
    let fixture = Fixture::new("different");
    let base = ascii_base(fixture.root());
    let binding = legacy_only_binding(&base);
    let current_source = binding.source_raw().as_bytes().to_vec();
    let current_target = binding.target_raw().as_bytes().to_vec();
    let recorded_source = b"/recorded-\xFF-\\-\n-source".to_vec();
    let recorded_target = b"/recorded-\x1b-\xE2\x80\xAE-target".to_vec();
    let cases = [
        (
            "both differ",
            recorded_source.clone(),
            recorded_target.clone(),
        ),
        (
            "target differs only",
            current_source.clone(),
            b"/recorded-other-target".to_vec(),
        ),
        (
            "source differs only",
            b"/recorded-other-source".to_vec(),
            current_target.clone(),
        ),
    ];
    let marker = marker_path(&base);
    for (label, source, target) in cases {
        assert!(
            source != current_source || target != current_target,
            "{label} must differ from the current candidate"
        );
        let bytes = encode_record(
            &source,
            &target,
            MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes(),
        );
        let decoded = MigrationIntentRecord::decode(&bytes).expect("valid different record");
        assert_eq!(decoded.source(), source.as_slice());
        assert_eq!(decoded.target(), target.as_slice());
        fs::write(&marker, bytes.as_slice()).expect("write different marker");
        let outcome = review_read_only(&fixture, &base, &marker, false, || review(&binding));
        assert!(outcome.is_read_only());
        let summary = expect_different(outcome);
        let expected_source = escape_inventory_display(OsStr::from_bytes(&source));
        let expected_target = escape_inventory_display(OsStr::from_bytes(&target));
        assert_eq!(
            summary.source_display(),
            expected_source.as_str(),
            "{label}"
        );
        assert_eq!(
            summary.target_display(),
            expected_target.as_str(),
            "{label}"
        );
        assert_eq!(summary.format(), "pending_migration_intent schema 1");
        assert_eq!(
            summary.confirmation_version(),
            MIGRATION_INTENT_CONFIRMATION_VERSION
        );
        if label == "both differ" {
            assert!(summary.source_display().contains("\\xFF"));
            assert!(summary.source_display().contains("\\x0A"));
            assert!(summary.target_display().contains("\\x1B"));
            assert!(summary.target_display().contains("\\u{202E}"));
        }
        let debug = format!("{summary:?}");
        assert!(
            !debug.contains('\n'),
            "summary Debug must not print raw newline"
        );
        assert!(
            !debug.contains('\u{1b}') && !debug.contains('\u{202E}'),
            "summary Debug must not print raw control/bidi characters"
        );
        assert_eq!(fs::read(&marker).expect("marker unchanged"), bytes);
    }
}

#[test]
fn invalid_records_report_invalid_record_without_raw_leak_or_writes() {
    let fixture = Fixture::new("invalid");
    let base = ascii_base(fixture.root());
    let binding = legacy_only_binding(&base);
    let marker = marker_path(&base);
    let valid = matching_record_bytes(&binding);
    let mut bad_magic = valid.clone();
    bad_magic[..8].copy_from_slice(b"BADMARK\0");
    let mut unknown_schema = valid.clone();
    unknown_schema[8..10].copy_from_slice(&2u16.to_be_bytes());
    let mut unknown_kind = valid.clone();
    unknown_kind[10] = 2;
    let mut unknown_flags = valid.clone();
    unknown_flags[11] = 1;
    let truncated = valid[..valid.len() - 1].to_vec();
    let mut trailing = valid.clone();
    trailing.extend_from_slice(b"trailing-bytes");
    let confirmation = MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("bad magic", bad_magic),
        ("unknown schema", unknown_schema),
        ("unknown kind", unknown_kind),
        ("unknown flags", unknown_flags),
        ("truncated", truncated),
        ("trailing", trailing),
        (
            "relative path",
            encode_record(b"relative/path", b"/valid/target", confirmation),
        ),
        (
            "root path",
            encode_record(b"/", b"/valid/target", confirmation),
        ),
        (
            "dotdot path",
            encode_record(b"/bad/../path", b"/valid/target", confirmation),
        ),
        (
            "trailing slash path",
            encode_record(b"/bad/trailing/", b"/valid/target", confirmation),
        ),
        (
            "unknown confirmation",
            encode_record(
                b"/valid/source",
                b"/valid/target",
                b"unknown-confirmation-v9",
            ),
        ),
        (
            "source equals target",
            encode_record(b"/same/path", b"/same/path", confirmation),
        ),
    ];
    for (index, (label, bytes)) in cases.iter().enumerate() {
        assert!(
            MigrationIntentRecord::decode(bytes).is_err(),
            "{label} must be rejected by the decoder"
        );
        let mut payload = bytes.clone();
        // A recognizable ASCII payload marker to catch accidental raw echoes.
        payload.extend_from_slice(b"RAW-LEAK-TOKEN");
        fs::write(&marker, payload.as_slice()).expect("write invalid marker");
        let outcome = review_read_only(&fixture, &base, &marker, false, || review(&binding));
        match outcome {
            MigrationReviewOutcome::InvalidRecord => {}
            other => panic!("case {index} ({label}) expected InvalidRecord, got {other:?}"),
        }
        let debug = format!("{outcome:?}");
        assert_eq!(debug, "InvalidRecord", "{label} debug leaked details");
        assert!(!debug.contains("RAW-LEAK-TOKEN"));
        assert!(!debug.contains("recorded-"));
        assert_eq!(fs::read(&marker).expect("marker unchanged"), payload);
    }
}

#[test]
fn absent_marker_reports_marker_absent_read_only() {
    let fixture = Fixture::new("absent");
    let base = ascii_base(fixture.root());
    let binding = legacy_only_binding(&base);
    let marker = marker_path(&base);
    assert_entry_absent(&marker);
    let outcome = review_read_only(&fixture, &base, &marker, false, || review(&binding));
    assert!(
        matches!(outcome, MigrationReviewOutcome::MarkerAbsent),
        "absent marker must map only to MarkerAbsent, got {outcome:?}"
    );
    assert_entry_absent(&marker);
    assert_new_root_absent(&base);
}
