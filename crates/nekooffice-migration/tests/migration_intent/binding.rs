use super::fixture::{
    TEST_BASE, binding_for, legacy_only, legacy_only_for, outcome, preflight_for, preflight_for_raw,
};
use nekooffice_migration::legacy_inventory::LegacyInventoryBinding;
use nekooffice_migration::migration_intent::{
    MIGRATION_INTENT_CONFIRMATION_VERSION, MIGRATION_INTENT_VERSION, MigrationIntentBinding as B,
    MigrationIntentBindingError as E, MigrationIntentRecord,
};
use nekooffice_migration::preflight::{MIGRATION_MARKER_ID, PreflightSummary};
use nekooffice_migration::{CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID};
use std::os::unix::ffi::OsStrExt;

#[test]
fn checked_legacy_only_binding_derives_legacy_source_proposed_target_and_marker() {
    let preflight = preflight_for(TEST_BASE);
    let outcomes = legacy_only();
    assert_eq!(
        preflight.summary(&outcomes),
        PreflightSummary::LegacyLocationNeedsMigrationReview
    );
    let binding = B::from_checked_legacy(&preflight, &outcomes, 3, 7).expect("valid binding");
    assert_eq!(binding.generation(), 3);
    assert_eq!(binding.epoch(), 7);
    let targets = preflight.targets();
    let new_root = targets[0].root.as_os_str().as_bytes();
    let legacy_root = targets[1].root.as_os_str().as_bytes();
    let marker_root = targets[2].root.as_os_str().as_bytes();
    assert_eq!(binding.source_raw().as_bytes(), legacy_root);
    assert_eq!(binding.target_raw().as_bytes(), new_root);
    assert_eq!(binding.marker_raw().as_bytes(), marker_root);
    assert_eq!(binding.slot_base().as_bytes(), TEST_BASE.as_bytes());
    assert_eq!(binding.slot_request().base(), binding.slot_base());

    let record = MigrationIntentRecord::decode(&binding.record_bytes()).expect("record");
    assert_eq!(record.source(), legacy_root);
    assert_eq!(record.target(), new_root);
    assert_eq!(
        record.confirmation_version(),
        MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes()
    );
    let intent = record.to_intent_binding().expect("shared intent binding");
    assert_eq!(intent.source(), legacy_root);
    assert_eq!(intent.target(), new_root);
    assert_eq!(intent.version(), MIGRATION_INTENT_VERSION.as_bytes());
    assert_eq!(
        intent.confirmation(),
        MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes()
    );
    assert_eq!(intent, binding.intent_binding());

    let debug = format!("{binding:?}");
    assert!(debug.contains("generation=3"));
    assert!(debug.contains("epoch=7"));
    assert!(!debug.contains("fixture-root"));
    assert!(!debug.contains("nko129-private"));
    assert_eq!(binding.clone(), binding);
}

#[test]
fn root_base_special_case_is_accepted_and_uses_single_slash_paths() {
    let preflight = preflight_for("/");
    let binding = B::from_checked_legacy(&preflight, &legacy_only_for(&preflight), 1, 1)
        .expect("root base binding");
    assert_eq!(binding.slot_base().as_bytes(), b"/");
    assert_eq!(binding.source_raw().as_bytes(), b"/dev.nekowite.app");
    assert_eq!(binding.target_raw().as_bytes(), b"/nekooffice");
    assert_eq!(binding.marker_raw().as_bytes(), b"/nekooffice.migration");
    assert_eq!(binding.slot_request().base().as_bytes(), b"/");
    let record = MigrationIntentRecord::decode(&binding.record_bytes()).expect("record");
    assert_eq!(record.source(), b"/dev.nekowite.app");
    assert_eq!(record.target(), b"/nekooffice");
}

#[test]
fn binding_preserves_non_utf8_raw_paths_and_hides_them_from_debug() {
    let base = b"/fixture-root/secret-\xFF\xFE";
    let preflight = preflight_for_raw(base);
    let binding = B::from_checked_legacy(&preflight, &legacy_only_for(&preflight), 1, 2)
        .expect("raw binding");
    let mut expected_source = base.to_vec();
    expected_source.extend_from_slice(b"/dev.nekowite.app");
    let mut expected_target = base.to_vec();
    expected_target.extend_from_slice(b"/nekooffice");
    assert_eq!(binding.source_raw().as_bytes(), expected_source.as_slice());
    assert_eq!(binding.target_raw().as_bytes(), expected_target.as_slice());
    assert_eq!(binding.slot_base().as_bytes(), base);
    let debug = format!("{binding:?}");
    assert!(!debug.contains("secret"));
    assert!(!debug.contains('\u{FFFD}'));
    let record = MigrationIntentRecord::decode(&binding.record_bytes()).expect("record");
    assert_eq!(record.source(), expected_source.as_slice());
    assert_eq!(record.target(), expected_target.as_slice());
}

#[test]
fn invalidation_epoch_updates_only_epoch_and_rejects_zero() {
    let binding = binding_for(TEST_BASE, 4, 9);
    let updated = binding
        .clone()
        .with_invalidation_epoch(10)
        .expect("nonzero epoch");
    assert_eq!(updated.generation(), 4);
    assert_eq!(updated.epoch(), 10);
    assert_eq!(updated.source_raw(), binding.source_raw());
    assert_eq!(updated.target_raw(), binding.target_raw());
    assert_eq!(updated.marker_raw(), binding.marker_raw());
    assert_eq!(binding.epoch(), 9);
    assert_eq!(
        binding.clone().with_invalidation_epoch(0),
        Err(E::ZeroEpoch)
    );
}

#[test]
fn binding_rejects_every_non_legacy_only_outcome_shape() {
    let preflight = preflight_for(TEST_BASE);
    let expect_rejected = |outcomes: &[nekooffice_migration::CandidateOutcome], error: E| {
        assert_eq!(
            B::from_checked_legacy(&preflight, outcomes, 1, 2),
            Err(error)
        );
    };
    expect_rejected(
        &[
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
        ],
        E::NotCheckedLegacyOnly,
    );
    expect_rejected(
        &[
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
        ],
        E::NotCheckedLegacyOnly,
    );
    expect_rejected(
        &[
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
        ],
        E::NotCheckedLegacyOnly,
    );
    expect_rejected(
        &[
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(MIGRATION_MARKER_ID, CandidateStatus::PresentUnverified),
        ],
        E::NotCheckedLegacyOnly,
    );
    for failed_index in 0..3 {
        let mut outcomes = legacy_only();
        outcomes[failed_index].status = CandidateStatus::Failed("probe error".to_owned());
        expect_rejected(&outcomes, E::NotCheckedLegacyOnly);
    }
    let mut reordered = legacy_only();
    reordered.swap(0, 1);
    assert_eq!(
        preflight.summary(&reordered),
        PreflightSummary::LegacyLocationNeedsMigrationReview
    );
    expect_rejected(&reordered, E::NotCheckedLegacyOnly);
    let mut duplicate = legacy_only();
    duplicate[1] = outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent);
    expect_rejected(&duplicate, E::NotCheckedLegacyOnly);
    let mut unknown = legacy_only();
    unknown[2].id = "unexpected";
    expect_rejected(&unknown, E::NotCheckedLegacyOnly);
    let mut extra = legacy_only();
    extra.push(outcome("extra.role", CandidateStatus::Absent));
    expect_rejected(&extra, E::NotCheckedLegacyOnly);
    let mut missing = legacy_only();
    missing.pop();
    expect_rejected(&missing, E::NotCheckedLegacyOnly);
    let mut contradiction = legacy_only();
    contradiction[1].status = CandidateStatus::Absent;
    expect_rejected(&contradiction, E::NotCheckedLegacyOnly);
}

#[test]
fn binding_rejects_zero_generation_and_zero_epoch() {
    let preflight = preflight_for(TEST_BASE);
    let outcomes = legacy_only();
    assert_eq!(
        B::from_checked_legacy(&preflight, &outcomes, 0, 2),
        Err(E::ZeroGeneration)
    );
    assert_eq!(
        B::from_checked_legacy(&preflight, &outcomes, 1, 0),
        Err(E::ZeroEpoch)
    );
    assert_eq!(
        B::from_checked_legacy(&preflight, &outcomes, 0, 0),
        Err(E::ZeroGeneration)
    );
}

#[test]
fn binding_is_distinct_from_read_only_legacy_inventory_binding() {
    let preflight = preflight_for(TEST_BASE);
    let outcomes = legacy_only();
    let preflight_binding = B::from_checked_legacy(&preflight, &outcomes, 1, 2).expect("valid");
    let inventory =
        LegacyInventoryBinding::from_checked_legacy(&preflight, &outcomes, 1, 2).expect("valid");
    assert_eq!(inventory.generation(), preflight_binding.generation());
    assert_eq!(inventory.epoch(), preflight_binding.epoch());
    assert_eq!(
        inventory.request().root().as_os_str().as_bytes(),
        preflight_binding.source_raw().as_bytes()
    );
}
