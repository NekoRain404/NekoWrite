use std::os::unix::ffi::OsStrExt;

use super::fixture::{binding, binding_for};
use nekooffice_migration::migration_intent::{
    MAX_MIGRATION_INTENT_CONFIRMATION_BYTES, MAX_MIGRATION_INTENT_PATH_BYTES,
    MIGRATION_INTENT_CONFIRMATION_VERSION, MIGRATION_INTENT_FLAGS, MIGRATION_INTENT_HEADER_BYTES,
    MIGRATION_INTENT_KIND_PENDING, MIGRATION_INTENT_MAGIC, MIGRATION_INTENT_SCHEMA_VERSION,
    MIGRATION_INTENT_VERSION, MIGRATION_MARKER_MAX_FILE_BYTES, MigrationIntentRecord,
    MigrationIntentRecordError as E,
};
use nekooffice_migration::persisted_intent::IntentBinding;

const CONFIRMATION: &[u8] = MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes();

fn raw_record(source: &[u8], target: &[u8], confirmation: &[u8]) -> Vec<u8> {
    raw_record_parts(1, 1, 0, source, target, confirmation)
}

fn raw_record_parts(
    schema: u16,
    kind: u8,
    flags: u8,
    source: &[u8],
    target: &[u8],
    confirmation: &[u8],
) -> Vec<u8> {
    let mut record = MIGRATION_INTENT_MAGIC.to_vec();
    record.extend_from_slice(&schema.to_be_bytes());
    record.push(kind);
    record.push(flags);
    for field in [source, target, confirmation] {
        let length = u32::try_from(field.len()).expect("bounded fixture field");
        record.extend_from_slice(&length.to_be_bytes());
        record.extend_from_slice(field);
    }
    record
}

#[test]
fn constants_match_the_frozen_record_layout_and_byte_budget() {
    assert_eq!(MIGRATION_INTENT_MAGIC, *b"NKOMARK\0");
    assert_eq!(MIGRATION_INTENT_SCHEMA_VERSION, 1);
    assert_eq!(MIGRATION_INTENT_KIND_PENDING, 1);
    assert_eq!(MIGRATION_INTENT_FLAGS, 0);
    assert_eq!(MIGRATION_INTENT_HEADER_BYTES, 12);
    assert_eq!(MAX_MIGRATION_INTENT_PATH_BYTES, 4096);
    assert_eq!(MAX_MIGRATION_INTENT_CONFIRMATION_BYTES, 128);
    assert_eq!(MIGRATION_MARKER_MAX_FILE_BYTES, 8344);
    assert_eq!(
        MIGRATION_INTENT_HEADER_BYTES
            + 3 * 4
            + 2 * MAX_MIGRATION_INTENT_PATH_BYTES
            + MAX_MIGRATION_INTENT_CONFIRMATION_BYTES,
        MIGRATION_MARKER_MAX_FILE_BYTES
    );
    assert_eq!(
        MIGRATION_INTENT_VERSION,
        "nko129-pending-migration-intent-v1"
    );
    assert_eq!(
        MIGRATION_INTENT_CONFIRMATION_VERSION,
        "nko129-record-migration-intent-v1"
    );
}

#[test]
fn binding_bytes_encode_exact_layout_and_round_trip_shared_intent_binding() {
    let binding = binding();
    let record = binding.record_bytes();
    let source = binding.source_raw().as_bytes();
    let target = binding.target_raw().as_bytes();
    let mut expected = b"NKOMARK\0".to_vec();
    expected.extend_from_slice(&1u16.to_be_bytes());
    expected.extend_from_slice(&[1, 0]);
    for field in [source, target, CONFIRMATION] {
        expected.extend_from_slice(&(field.len() as u32).to_be_bytes());
        expected.extend_from_slice(field);
    }
    assert_eq!(record, expected);

    let decoded = MigrationIntentRecord::decode(&record).expect("valid record");
    assert_eq!(decoded.source(), source);
    assert_eq!(decoded.target(), target);
    assert_eq!(decoded.confirmation_version(), CONFIRMATION);
    assert_eq!(decoded.encode(), record);

    let intent = decoded.to_intent_binding().expect("shared binding");
    assert_eq!(intent.source(), source);
    assert_eq!(intent.target(), target);
    assert_eq!(intent.version(), MIGRATION_INTENT_VERSION.as_bytes());
    assert_eq!(intent.confirmation(), CONFIRMATION);
    assert_eq!(intent, binding.intent_binding());
    assert_eq!(
        intent,
        IntentBinding::new(
            source,
            target,
            MIGRATION_INTENT_VERSION.as_bytes(),
            MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes()
        )
        .expect("shared binding shape")
    );
    assert!(binding.matches_record(&decoded));
    assert!(!binding_for("/fixture-root/other-private", 1, 1).matches_record(&decoded));
}

#[test]
fn debug_and_errors_never_expose_raw_bytes() {
    let binding = binding_for("/fixture-root/private-sentinel", 1, 1);
    let record = MigrationIntentRecord::decode(&binding.record_bytes()).expect("valid");
    let debug = format!("{record:?}");
    assert!(debug.contains("source_len="));
    assert!(!debug.contains("private-sentinel"));
    for error in [
        E::RecordTooLong,
        E::Truncated,
        E::InvalidMagic,
        E::UnsupportedSchema,
        E::UnsupportedKind,
        E::UnsupportedFlags,
        E::EmptySource,
        E::SourceTooLong,
        E::InvalidSource,
        E::EmptyTarget,
        E::TargetTooLong,
        E::InvalidTarget,
        E::EmptyConfirmationVersion,
        E::ConfirmationVersionTooLong,
        E::UnsupportedConfirmationVersion,
        E::SourceEqualsTarget,
        E::LengthOverflow,
        E::TrailingBytes,
    ] {
        let text = format!("{error:?} {error}");
        assert!(!text.contains("private-sentinel"));
        assert!(!text.contains("/fixture-root"));
    }
}

#[test]
fn decoder_rejects_unknown_magic_schema_kind_and_flags() {
    let original = binding().record_bytes();
    for index in 0..8 {
        let mut invalid = original.clone();
        invalid[index] ^= 0xFF;
        assert_eq!(
            MigrationIntentRecord::decode(&invalid),
            Err(E::InvalidMagic),
            "magic byte {index}"
        );
    }
    for schema in [0u16, 2, u16::MAX] {
        let mut invalid = original.clone();
        invalid[8..10].copy_from_slice(&schema.to_be_bytes());
        assert_eq!(
            MigrationIntentRecord::decode(&invalid),
            Err(E::UnsupportedSchema)
        );
    }
    for kind in [0u8, 2, u8::MAX] {
        let mut invalid = original.clone();
        invalid[10] = kind;
        assert_eq!(
            MigrationIntentRecord::decode(&invalid),
            Err(E::UnsupportedKind)
        );
    }
    for flags in [1u8, 0x80, u8::MAX] {
        let mut invalid = original.clone();
        invalid[11] = flags;
        assert_eq!(
            MigrationIntentRecord::decode(&invalid),
            Err(E::UnsupportedFlags)
        );
    }
}

#[test]
fn decoder_rejects_every_invalid_root_path_shape_and_equal_roots() {
    let ok = raw_record(b"/nekooffice", b"/other/target", CONFIRMATION);
    assert!(MigrationIntentRecord::decode(&ok).is_ok());
    let ok_target = raw_record(b"/old/dev.nekowite.app", b"/nekooffice", CONFIRMATION);
    assert!(MigrationIntentRecord::decode(&ok_target).is_ok());
    let shortest = raw_record(b"/a", b"/b", CONFIRMATION);
    assert!(MigrationIntentRecord::decode(&shortest).is_ok());

    for (bad, expected) in [
        (b"/".as_slice(), E::InvalidSource),
        (b"/a/", E::InvalidSource),
        (b"/a//b", E::InvalidSource),
        (b"/a/./b", E::InvalidSource),
        (b"/a/../b", E::InvalidSource),
        (b"relative/path", E::InvalidSource),
        (b"/a\0b", E::InvalidSource),
    ] {
        let record = raw_record(bad, b"/other/target", CONFIRMATION);
        assert_eq!(
            MigrationIntentRecord::decode(&record),
            Err(expected),
            "source {:?}",
            String::from_utf8_lossy(bad)
        );
    }
    for (bad, expected) in [
        (b"/".as_slice(), E::InvalidTarget),
        (b"/a/", E::InvalidTarget),
        (b"/a//b", E::InvalidTarget),
        (b"/a/./b", E::InvalidTarget),
        (b"/a/../b", E::InvalidTarget),
        (b"relative/path", E::InvalidTarget),
        (b"/a\0b", E::InvalidTarget),
    ] {
        let record = raw_record(b"/old/dev.nekowite.app", bad, CONFIRMATION);
        assert_eq!(
            MigrationIntentRecord::decode(&record),
            Err(expected),
            "target {:?}",
            String::from_utf8_lossy(bad)
        );
    }
    let equal = raw_record(b"/nekooffice", b"/nekooffice", CONFIRMATION);
    assert_eq!(
        MigrationIntentRecord::decode(&equal),
        Err(E::SourceEqualsTarget)
    );
    let empty_source = raw_record(b"", b"/target", CONFIRMATION);
    assert_eq!(
        MigrationIntentRecord::decode(&empty_source),
        Err(E::EmptySource)
    );
    let empty_target = raw_record(b"/source", b"", CONFIRMATION);
    assert_eq!(
        MigrationIntentRecord::decode(&empty_target),
        Err(E::EmptyTarget)
    );
}

#[test]
fn decoder_enforces_the_4096_path_boundary_and_4097_rejection() {
    let path_4096 = format!("/{}", "a".repeat(MAX_MIGRATION_INTENT_PATH_BYTES - 1));
    let other_4096 = format!("/{}", "b".repeat(MAX_MIGRATION_INTENT_PATH_BYTES - 1));
    assert_eq!(path_4096.len(), 4096);
    let record = raw_record(path_4096.as_bytes(), other_4096.as_bytes(), CONFIRMATION);
    let decoded = MigrationIntentRecord::decode(&record).expect("4096-byte paths");
    assert_eq!(decoded.source(), path_4096.as_bytes());
    assert_eq!(decoded.encode(), record);

    let path_4097 = format!("/{}", "a".repeat(MAX_MIGRATION_INTENT_PATH_BYTES));
    let record = raw_record(path_4097.as_bytes(), b"/target", CONFIRMATION);
    assert_eq!(
        MigrationIntentRecord::decode(&record),
        Err(E::SourceTooLong)
    );
    let record = raw_record(b"/source", path_4097.as_bytes(), CONFIRMATION);
    assert_eq!(
        MigrationIntentRecord::decode(&record),
        Err(E::TargetTooLong)
    );
}

#[test]
fn decoder_enforces_confirmation_bounds_and_exact_known_version() {
    let empty = raw_record(b"/source", b"/target", b"");
    assert_eq!(
        MigrationIntentRecord::decode(&empty),
        Err(E::EmptyConfirmationVersion)
    );
    let one = raw_record(b"/source", b"/target", b"x");
    assert_eq!(
        MigrationIntentRecord::decode(&one),
        Err(E::UnsupportedConfirmationVersion)
    );
    let max_128 = vec![b'x'; MAX_MIGRATION_INTENT_CONFIRMATION_BYTES];
    let record = raw_record(b"/source", b"/target", &max_128);
    assert_eq!(
        MigrationIntentRecord::decode(&record),
        Err(E::UnsupportedConfirmationVersion)
    );
    let too_long = vec![b'x'; MAX_MIGRATION_INTENT_CONFIRMATION_BYTES + 1];
    let record = raw_record(b"/source", b"/target", &too_long);
    assert_eq!(
        MigrationIntentRecord::decode(&record),
        Err(E::ConfirmationVersionTooLong)
    );
    let mut wrong = CONFIRMATION.to_vec();
    *wrong.last_mut().expect("nonempty") = b'2';
    let record = raw_record(b"/source", b"/target", &wrong);
    assert_eq!(
        MigrationIntentRecord::decode(&record),
        Err(E::UnsupportedConfirmationVersion)
    );
    let unknown = raw_record(b"/source", b"/target", b"nko129-record-migration-intent-v2");
    assert_eq!(
        MigrationIntentRecord::decode(&unknown),
        Err(E::UnsupportedConfirmationVersion)
    );
}

#[test]
fn decoder_rejects_every_truncation_trailing_bytes_and_field_length_overflow() {
    let record = binding().record_bytes();
    for end in 0..record.len() {
        assert_eq!(
            MigrationIntentRecord::decode(&record[..end]),
            Err(E::Truncated),
            "truncation at {end}"
        );
    }
    let mut trailing = record.clone();
    trailing.push(0);
    assert_eq!(
        MigrationIntentRecord::decode(&trailing),
        Err(E::TrailingBytes)
    );

    let source_offset = MIGRATION_INTENT_HEADER_BYTES;
    let mut overflow = record.clone();
    overflow[source_offset..source_offset + 4].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(
        MigrationIntentRecord::decode(&overflow),
        Err(E::SourceTooLong)
    );

    let decoded = MigrationIntentRecord::decode(&record).expect("valid");
    let target_offset = source_offset + 4 + decoded.source().len();
    let mut overflow = record.clone();
    overflow[target_offset..target_offset + 4].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(
        MigrationIntentRecord::decode(&overflow),
        Err(E::TargetTooLong)
    );
    let confirmation_offset = target_offset + 4 + decoded.target().len();
    let mut overflow = record.clone();
    overflow[confirmation_offset..confirmation_offset + 4].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(
        MigrationIntentRecord::decode(&overflow),
        Err(E::ConfirmationVersionTooLong)
    );
}

#[test]
fn total_limit_matches_8344_and_rejects_8345_before_reading_fields() {
    let source = format!("/{}", "a".repeat(MAX_MIGRATION_INTENT_PATH_BYTES - 1));
    let target = format!("/{}", "b".repeat(MAX_MIGRATION_INTENT_PATH_BYTES - 1));
    let confirmation_128 = vec![b'x'; MAX_MIGRATION_INTENT_CONFIRMATION_BYTES];
    let at_limit = raw_record(source.as_bytes(), target.as_bytes(), &confirmation_128);
    assert_eq!(at_limit.len(), MIGRATION_MARKER_MAX_FILE_BYTES);
    assert_eq!(
        MigrationIntentRecord::decode(&at_limit),
        Err(E::UnsupportedConfirmationVersion)
    );
    let mut over = at_limit.clone();
    over.push(0);
    assert_eq!(over.len(), 8345);
    assert_eq!(MigrationIntentRecord::decode(&over), Err(E::RecordTooLong));
    assert_eq!(
        MigrationIntentRecord::decode(&vec![0u8; 8345]),
        Err(E::RecordTooLong)
    );

    let max_valid = raw_record(source.as_bytes(), target.as_bytes(), CONFIRMATION);
    assert_eq!(max_valid.len(), 24 + 4096 + 4096 + CONFIRMATION.len());
    let decoded = MigrationIntentRecord::decode(&max_valid).expect("bounded valid record");
    assert_eq!(decoded.encode(), max_valid);
}
