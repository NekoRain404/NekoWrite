use std::os::unix::ffi::OsStrExt;

use super::fixture::{
    TEST_BASE, matching_record, pending_binding_for, raw_record, raw_record_parts,
};
use nekooffice_migration::migration_intent::{
    MAX_MIGRATION_INTENT_PATH_BYTES, MIGRATION_INTENT_CONFIRMATION_VERSION,
    MIGRATION_MARKER_MAX_FILE_BYTES, MigrationIntentRecord, MigrationIntentRecordError as E,
};

const CONFIRMATION: &[u8] = MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes();

#[test]
fn pending_reconciliation_record_round_trips_through_the_existing_codec() {
    let binding = pending_binding_for(TEST_BASE, 1, 1);
    let bytes = matching_record(&binding);
    let record = MigrationIntentRecord::decode(&bytes).expect("valid pending record");
    assert_eq!(record.source(), binding.source_raw().as_bytes());
    assert_eq!(record.target(), binding.target_raw().as_bytes());
    assert_eq!(record.confirmation_version(), CONFIRMATION);
    assert_eq!(record.encode(), bytes);
    let debug = format!("{record:?}");
    assert!(debug.contains("source_len="));
    assert!(!debug.contains("fixture-root"));
}

#[test]
fn existing_decode_boundaries_are_unchanged() {
    let source_4096 = format!("/{}", "a".repeat(MAX_MIGRATION_INTENT_PATH_BYTES - 1));
    let target_4096 = format!("/{}", "b".repeat(MAX_MIGRATION_INTENT_PATH_BYTES - 1));
    assert_eq!(source_4096.len(), 4096);
    let at_paths_limit = raw_record(source_4096.as_bytes(), target_4096.as_bytes(), CONFIRMATION);
    let decoded = MigrationIntentRecord::decode(&at_paths_limit).expect("4096-byte paths");
    assert_eq!(decoded.encode(), at_paths_limit);

    let path_4097 = format!("/{}", "a".repeat(MAX_MIGRATION_INTENT_PATH_BYTES));
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record(path_4097.as_bytes(), b"/target", CONFIRMATION)),
        Err(E::SourceTooLong)
    );
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record(b"/source", path_4097.as_bytes(), CONFIRMATION)),
        Err(E::TargetTooLong)
    );

    let confirmation_128 = vec![b'x'; 128];
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record(b"/source", b"/target", &confirmation_128)),
        Err(E::UnsupportedConfirmationVersion)
    );
    let confirmation_129 = vec![b'x'; 129];
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record(b"/source", b"/target", &confirmation_129)),
        Err(E::ConfirmationVersionTooLong)
    );

    let at_total_limit = raw_record(
        source_4096.as_bytes(),
        target_4096.as_bytes(),
        &confirmation_128,
    );
    assert_eq!(at_total_limit.len(), MIGRATION_MARKER_MAX_FILE_BYTES);
    assert_eq!(
        MigrationIntentRecord::decode(&at_total_limit),
        Err(E::UnsupportedConfirmationVersion)
    );
    let mut over_total_limit = at_total_limit;
    over_total_limit.push(0);
    assert_eq!(over_total_limit.len(), MIGRATION_MARKER_MAX_FILE_BYTES + 1);
    assert_eq!(
        MigrationIntentRecord::decode(&over_total_limit),
        Err(E::RecordTooLong)
    );

    let valid = raw_record(b"/source", b"/target", CONFIRMATION);
    for end in 0..valid.len() {
        assert_eq!(
            MigrationIntentRecord::decode(&valid[..end]),
            Err(E::Truncated),
            "truncation at {end}"
        );
    }
    let mut trailing = valid.clone();
    trailing.push(0);
    assert_eq!(
        MigrationIntentRecord::decode(&trailing),
        Err(E::TrailingBytes)
    );
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record_parts(
            2,
            1,
            0,
            b"/source",
            b"/target",
            CONFIRMATION
        )),
        Err(E::UnsupportedSchema)
    );
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record_parts(
            1,
            2,
            0,
            b"/source",
            b"/target",
            CONFIRMATION
        )),
        Err(E::UnsupportedKind)
    );
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record_parts(
            1,
            1,
            1,
            b"/source",
            b"/target",
            CONFIRMATION
        )),
        Err(E::UnsupportedFlags)
    );
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record(b"/same", b"/same", CONFIRMATION)),
        Err(E::SourceEqualsTarget)
    );
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record(b"relative", b"/target", CONFIRMATION)),
        Err(E::InvalidSource)
    );
    assert_eq!(
        MigrationIntentRecord::decode(&raw_record(b"/source", b"/target/", CONFIRMATION)),
        Err(E::InvalidTarget)
    );
}
