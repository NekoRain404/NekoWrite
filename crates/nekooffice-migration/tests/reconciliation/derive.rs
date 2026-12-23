use std::os::unix::ffi::OsStrExt;

use super::fixture::{
    TEST_BASE, legacy_only_for, pending_binding_for, pending_binding_for_raw, pending_outcomes,
    preflight_for, preflight_for_raw,
};
use nekooffice_migration::migration_intent::{
    MIGRATION_INTENT_CONFIRMATION_VERSION, MigrationIntentBinding, MigrationIntentRecord,
};
use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::reconciliation::PendingMigrationBinding;

fn assert_same_derivation(preflight: &Preflight) {
    let legacy =
        MigrationIntentBinding::from_checked_legacy(preflight, &legacy_only_for(preflight), 9, 11)
            .expect("legacy binding");
    let pending = PendingMigrationBinding::from_checked_pending(
        preflight,
        &pending_outcomes(preflight),
        9,
        11,
    )
    .expect("pending binding");
    assert_eq!(pending.source_raw(), legacy.source_raw());
    assert_eq!(pending.target_raw(), legacy.target_raw());
    assert_eq!(pending.marker_raw(), legacy.marker_raw());
    assert_eq!(pending.slot_request(), legacy.slot_request());
    assert_eq!(pending.generation(), legacy.generation());
    assert_eq!(pending.epoch(), legacy.epoch());

    let record = MigrationIntentRecord::decode(&legacy.record_bytes()).expect("legacy record");
    assert_eq!(record.source(), pending.source_raw().as_bytes());
    assert_eq!(record.target(), pending.target_raw().as_bytes());
    assert_eq!(
        record.confirmation_version(),
        MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes()
    );
    assert_eq!(record.encode(), legacy.record_bytes());
}

#[test]
fn reconciliation_and_migration_intent_binding_derive_identical_paths() {
    assert_same_derivation(&preflight_for(TEST_BASE));
    assert_same_derivation(&preflight_for("/"));
    assert_same_derivation(&preflight_for_raw(b"/fixture-root/raw-\xFF\xFE"));
}

#[test]
fn convenience_fixtures_agree_with_direct_derivation() {
    let direct = pending_binding_for(TEST_BASE, 3, 7);
    let legacy = MigrationIntentBinding::from_checked_legacy(
        &preflight_for(TEST_BASE),
        &legacy_only_for(&preflight_for(TEST_BASE)),
        1,
        1,
    )
    .expect("legacy");
    assert_eq!(direct.source_raw(), legacy.source_raw());
    assert_eq!(direct.target_raw(), legacy.target_raw());
    assert_eq!(direct.marker_raw(), legacy.marker_raw());

    let raw = pending_binding_for_raw(b"/fixture-root/raw-\xFF", 2, 5);
    let raw_preflight = preflight_for_raw(b"/fixture-root/raw-\xFF");
    assert_eq!(
        raw.slot_request().base().as_bytes(),
        raw_preflight.targets()[0]
            .root
            .as_os_str()
            .as_bytes()
            .strip_suffix(b"/nekooffice")
            .expect("shared parent")
    );
}
