use std::ffi::OsStr;

use super::fixture::{
    TEST_BASE, outcome, pending_binding_for, pending_binding_for_raw, pending_outcomes,
    pending_outcomes_for, preflight_for, preflight_for_raw,
};
use nekooffice_migration::preflight::{MIGRATION_MARKER_ID, PreflightSummary};
use nekooffice_migration::reconciliation::{
    PendingMigrationBinding as B, PendingMigrationBindingError as E,
};
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID,
};

fn statuses_outcomes(
    new_status: CandidateStatus,
    legacy_status: CandidateStatus,
    marker_status: CandidateStatus,
) -> Vec<CandidateOutcome> {
    vec![
        outcome(NEKOFFICE_CANDIDATE_ID, new_status),
        outcome(LEGACY_CANDIDATE_ID, legacy_status),
        outcome(MIGRATION_MARKER_ID, marker_status),
    ]
}

#[test]
fn accepts_marker_present_with_every_new_and_legacy_status_combination() {
    let preflight = preflight_for(TEST_BASE);
    let targets = preflight.targets();
    for new_status in [CandidateStatus::Absent, CandidateStatus::PresentUnverified] {
        for legacy_status in [CandidateStatus::Absent, CandidateStatus::PresentUnverified] {
            let outcomes =
                pending_outcomes_for(&preflight, new_status.clone(), legacy_status.clone());
            assert_eq!(
                preflight.summary(&outcomes),
                PreflightSummary::ReconciliationRequired
            );
            let binding = B::from_checked_pending(&preflight, &outcomes, 5, 8)
                .expect("valid pending binding");
            assert_eq!(binding.generation(), 5);
            assert_eq!(binding.epoch(), 8);
            assert_eq!(binding.source_raw(), targets[1].root.as_os_str());
            assert_eq!(binding.target_raw(), targets[0].root.as_os_str());
            assert_eq!(binding.marker_raw(), targets[2].root.as_os_str());
            assert_eq!(binding.slot_request().base(), OsStr::new(TEST_BASE));
            let debug = format!("{binding:?}");
            assert!(debug.contains("generation=5"));
            assert!(debug.contains("epoch=8"));
            assert!(!debug.contains("fixture-root"));
            assert!(!debug.contains("nko129"));
            assert!(!debug.contains("nekooffice"));
            assert_eq!(binding.clone(), binding);
        }
    }
}

#[test]
fn root_base_slot_is_accepted_and_derives_single_slash_paths() {
    let preflight = preflight_for("/");
    let outcomes = pending_outcomes(&preflight);
    let binding =
        B::from_checked_pending(&preflight, &outcomes, 1, 1).expect("root base pending binding");
    assert_eq!(binding.slot_request().base(), OsStr::new("/"));
    assert_eq!(binding.source_raw(), OsStr::new("/dev.nekowite.app"));
    assert_eq!(binding.target_raw(), OsStr::new("/nekooffice"));
    assert_eq!(binding.marker_raw(), OsStr::new("/nekooffice.migration"));
}

#[test]
fn non_utf8_raw_paths_stay_raw_and_debug_shows_only_lengths() {
    let base = b"/fixture-root/secret-\xFF\xFE";
    let binding = pending_binding_for_raw(base, 1, 2);
    let mut expected_source = base.to_vec();
    expected_source.extend_from_slice(b"/dev.nekowite.app");
    let mut expected_target = base.to_vec();
    expected_target.extend_from_slice(b"/nekooffice");
    let mut expected_marker = base.to_vec();
    expected_marker.extend_from_slice(b"/nekooffice.migration");
    assert_eq!(binding.source_raw().as_encoded_bytes(), expected_source);
    assert_eq!(binding.target_raw().as_encoded_bytes(), expected_target);
    assert_eq!(binding.marker_raw().as_encoded_bytes(), expected_marker);
    let debug = format!("{binding:?}");
    assert!(!debug.contains("secret"));
    assert!(!debug.contains('\u{FFFD}'));
    assert!(debug.contains("source_len="));
}

#[test]
fn invalidation_epoch_updates_only_epoch_and_rejects_zero() {
    let binding = pending_binding_for(TEST_BASE, 4, 9);
    let updated = binding
        .clone()
        .with_invalidation_epoch(10)
        .expect("nonzero epoch");
    assert_eq!(updated.generation(), 4);
    assert_eq!(updated.epoch(), 10);
    assert_eq!(updated.source_raw(), binding.source_raw());
    assert_eq!(updated.target_raw(), binding.target_raw());
    assert_eq!(updated.marker_raw(), binding.marker_raw());
    assert_eq!(updated.slot_request(), binding.slot_request());
    assert_eq!(binding.epoch(), 9);
    assert_eq!(binding.with_invalidation_epoch(0), Err(E::ZeroEpoch));
}

#[test]
fn rejects_marker_absent_failed_duplicate_missing_extra_unknown_and_reordered() {
    let preflight = preflight_for(TEST_BASE);
    let targets = preflight.targets();
    let valid = pending_outcomes(&preflight);
    let reject = |outcomes: &[CandidateOutcome], error: E| {
        assert_eq!(
            B::from_checked_pending(&preflight, outcomes, 1, 2),
            Err(error)
        );
    };

    reject(&[], E::NotCheckedPending);
    reject(&valid[..2], E::NotCheckedPending);
    let mut extra = valid.clone();
    extra.push(valid[0].clone());
    reject(&extra, E::NotCheckedPending);

    reject(
        &statuses_outcomes(
            CandidateStatus::Absent,
            CandidateStatus::Absent,
            CandidateStatus::Absent,
        ),
        E::NotCheckedPending,
    );
    reject(
        &statuses_outcomes(
            CandidateStatus::PresentUnverified,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
        ),
        E::NotCheckedPending,
    );
    for failed_index in 0..3 {
        let mut statuses = [
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::PresentUnverified,
        ];
        statuses[failed_index] = CandidateStatus::Failed("private-sentinel".to_owned());
        let outcomes = vec![
            outcome(targets[0].id, statuses[0].clone()),
            outcome(targets[1].id, statuses[1].clone()),
            outcome(targets[2].id, statuses[2].clone()),
        ];
        let error = B::from_checked_pending(&preflight, &outcomes, 1, 2)
            .expect_err("failed probe must be rejected");
        assert_eq!(error, E::NotCheckedPending);
        assert!(!format!("{error:?}").contains("private-sentinel"));
    }

    // Duplicate id keeps length three but cannot form a unique role set.
    let duplicate = vec![
        outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
        outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::PresentUnverified),
        outcome(MIGRATION_MARKER_ID, CandidateStatus::PresentUnverified),
    ];
    reject(&duplicate, E::NotCheckedPending);

    let unknown = vec![
        outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
        outcome("unexpected.role", CandidateStatus::PresentUnverified),
        outcome(MIGRATION_MARKER_ID, CandidateStatus::PresentUnverified),
    ];
    reject(&unknown, E::NotCheckedPending);

    // Reordered roles still satisfy the order-insensitive summary, so the
    // explicit fixed-role re-proof has to reject them.
    let reordered = vec![valid[1].clone(), valid[0].clone(), valid[2].clone()];
    assert_eq!(
        preflight.summary(&reordered),
        PreflightSummary::ReconciliationRequired
    );
    reject(&reordered, E::NotCheckedPending);
    let marker_first = vec![valid[2].clone(), valid[0].clone(), valid[1].clone()];
    assert_eq!(
        preflight.summary(&marker_first),
        PreflightSummary::ReconciliationRequired
    );
    reject(&marker_first, E::NotCheckedPending);
}

#[test]
fn rejects_zero_generation_and_zero_epoch_before_derivation() {
    let preflight = preflight_for(TEST_BASE);
    let outcomes = pending_outcomes(&preflight);
    assert_eq!(
        B::from_checked_pending(&preflight, &outcomes, 0, 1),
        Err(E::ZeroGeneration)
    );
    assert_eq!(
        B::from_checked_pending(&preflight, &outcomes, 1, 0),
        Err(E::ZeroEpoch)
    );
    assert_eq!(
        B::from_checked_pending(&preflight, &outcomes, 0, 0),
        Err(E::ZeroGeneration)
    );
}

#[test]
fn pending_binding_debug_never_contains_raw_paths_from_any_construction() {
    let preflight = preflight_for_raw(b"/fixture-root/private-\xFF");
    let outcomes = pending_outcomes(&preflight);
    let binding = B::from_checked_pending(&preflight, &outcomes, 1, 1).expect("valid binding");
    let debug = format!("{binding:?}");
    assert!(!debug.contains("fixture-root"));
    assert!(!debug.contains("private"));
    let error_debug = format!("{:?}", E::TargetDerivationFailed);
    assert!(!error_debug.contains("fixture-root"));
}
