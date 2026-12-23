use super::legacy_inventory_fixture::{
    TEST_BASE, legacy_only, outcome, preflight_for, preflight_for_raw, raw_base_bytes,
};
use nekooffice_migration::legacy_inventory::LegacyInventoryBindingError as E;
use nekooffice_migration::preflight::{MIGRATION_MARKER_ID, PreflightSummary};
use nekooffice_migration::{
    CandidateStatus, LEGACY_CANDIDATE_ID, LegacyInventoryBinding, NEKOFFICE_CANDIDATE_ID,
};
use std::os::unix::ffi::OsStrExt;

#[test]
fn valid_legacy_only_check_derives_request_from_the_legacy_role() {
    let preflight = preflight_for(TEST_BASE);
    let outcomes = legacy_only();
    assert_eq!(
        preflight.summary(&outcomes),
        PreflightSummary::LegacyLocationNeedsMigrationReview
    );
    let binding =
        LegacyInventoryBinding::from_checked_legacy(&preflight, &outcomes, 3, 7).expect("valid");
    assert_eq!(binding.generation(), 3);
    assert_eq!(binding.epoch(), 7);
    let targets = preflight.targets();
    let legacy_raw = targets[1].root.as_os_str().as_bytes();
    assert_eq!(binding.request().root().as_os_str().as_bytes(), legacy_raw);
    assert_ne!(legacy_raw, targets[0].root.as_os_str().as_bytes());
    assert_ne!(legacy_raw, targets[2].root.as_os_str().as_bytes());
    assert_eq!(
        binding.root_escaped_display(),
        String::from_utf8(legacy_raw.to_vec()).expect("fixture base is UTF-8")
    );
    let debug = format!("{binding:?}");
    assert!(debug.contains("generation=3"));
    assert!(debug.contains("epoch=7"));
    assert!(!debug.contains("fixture-root"));
    assert!(!debug.contains("nko118-private"));
    assert_eq!(binding.clone(), binding);
}

#[test]
fn binding_preserves_non_utf8_legacy_bytes_and_escapes_only_for_display() {
    let base = b"/fixture-root/secret-\xFF\xFE";
    let preflight = preflight_for_raw(base);
    let binding = LegacyInventoryBinding::from_checked_legacy(&preflight, &legacy_only(), 1, 2)
        .expect("valid raw binding");
    let expected = raw_base_bytes(base, LEGACY_CANDIDATE_ID.as_bytes());
    assert_eq!(binding.request().root().as_os_str().as_bytes(), expected);
    assert_eq!(
        binding.root_escaped_display(),
        "/fixture-root/secret-\\xFF\\xFE/dev.nekowite.app"
    );
    let debug = format!("{binding:?}");
    assert!(!debug.contains("secret"));
    assert!(!debug.contains('\u{FFFD}'));
}

#[test]
fn binding_rejects_every_non_legacy_only_outcome_shape() {
    let preflight = preflight_for(TEST_BASE);
    let expect_rejected = |outcomes: &[nekooffice_migration::CandidateOutcome], error: E| {
        assert_eq!(
            LegacyInventoryBinding::from_checked_legacy(&preflight, outcomes, 1, 2),
            Err(error)
        );
    };

    // Both present (conflict).
    expect_rejected(
        &[
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
        ],
        E::NotCheckedLegacyOnly,
    );
    // New-only.
    expect_rejected(
        &[
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
        ],
        E::NotCheckedLegacyOnly,
    );
    // All absent.
    expect_rejected(
        &[
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
        ],
        E::NotCheckedLegacyOnly,
    );
    // Marker present overrides legacy-only.
    expect_rejected(
        &[
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(MIGRATION_MARKER_ID, CandidateStatus::PresentUnverified),
        ],
        E::NotCheckedLegacyOnly,
    );
    // Failed probe in each role.
    for failed_index in 0..3 {
        let mut outcomes = legacy_only();
        outcomes[failed_index].status = CandidateStatus::Failed("probe error".to_owned());
        expect_rejected(&outcomes, E::NotCheckedLegacyOnly);
    }
    // Unknown id (indeterminate).
    let mut with_unknown = legacy_only();
    with_unknown[2].id = "unexpected";
    expect_rejected(&with_unknown, E::NotCheckedLegacyOnly);
    let mut extra = legacy_only();
    extra.push(outcome("extra.role", CandidateStatus::Absent));
    expect_rejected(&extra, E::NotCheckedLegacyOnly);
    // Missing outcome.
    let mut missing = legacy_only();
    missing.pop();
    expect_rejected(&missing, E::NotCheckedLegacyOnly);
    // Duplicate outcome replacing one role.
    expect_rejected(
        &[
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::Absent),
        ],
        E::NotCheckedLegacyOnly,
    );
    // Wrong order: summary alone would still accept the set, so the binding
    // must reject the reordered collection.
    let reordered = vec![
        outcome(LEGACY_CANDIDATE_ID, CandidateStatus::PresentUnverified),
        outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
        outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
    ];
    assert_eq!(
        preflight.summary(&reordered),
        PreflightSummary::LegacyLocationNeedsMigrationReview
    );
    expect_rejected(&reordered, E::NotCheckedLegacyOnly);
    let rotated = vec![
        outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
        outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
        outcome(LEGACY_CANDIDATE_ID, CandidateStatus::PresentUnverified),
    ];
    expect_rejected(&rotated, E::NotCheckedLegacyOnly);
    // Wrong role pairing: legacy-shaped statuses assigned to the wrong ids.
    let swapped_statuses = vec![
        outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::PresentUnverified),
        outcome(LEGACY_CANDIDATE_ID, CandidateStatus::Absent),
        outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
    ];
    expect_rejected(&swapped_statuses, E::NotCheckedLegacyOnly);
    // Truncated collection (still contains all three ids) is not complete.
    let mut truncated = legacy_only();
    truncated.truncate(2);
    expect_rejected(&truncated, E::NotCheckedLegacyOnly);
}

#[test]
fn binding_rejects_zero_generation_and_epoch() {
    let preflight = preflight_for(TEST_BASE);
    let outcomes = legacy_only();
    assert_eq!(
        LegacyInventoryBinding::from_checked_legacy(&preflight, &outcomes, 0, 1),
        Err(E::ZeroGeneration)
    );
    assert_eq!(
        LegacyInventoryBinding::from_checked_legacy(&preflight, &outcomes, 1, 0),
        Err(E::ZeroEpoch)
    );
    assert_eq!(
        LegacyInventoryBinding::from_checked_legacy(&preflight, &outcomes, 0, 0),
        Err(E::ZeroGeneration)
    );
    assert!(LegacyInventoryBinding::from_checked_legacy(&preflight, &outcomes, 1, 1).is_ok());
}

#[test]
fn binding_errors_hide_raw_paths_and_are_finite() {
    let preflight = preflight_for_raw(b"/fixture-root/secret-err-\xFF");
    let outcomes = legacy_only();
    let error = LegacyInventoryBinding::from_checked_legacy(&preflight, &outcomes, 0, 1)
        .expect_err("zero generation");
    assert_eq!(error, E::ZeroGeneration);
    let debug = format!("{error:?}");
    assert_eq!(debug, "ZeroGeneration");
    let message = error.to_string();
    assert!(!message.contains("secret"));
}
