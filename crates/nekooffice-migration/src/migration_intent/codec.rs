//! Bounded byte codec for the NKO-118/129 pending migration intent record.
//!
//! Layout is fixed and unauthenticated: `NKOMARK\0` (8 bytes), u16BE schema
//! `1`, u8 kind `1` (pending intent), u8 flags `0`, then three u32BE
//! length-prefixed raw fields: source root (legacy), target root (proposed),
//! and confirmation version. Decode rejects oversized input before reading any
//! header field, then bounds each field before slicing; the 24-byte framing
//! plus the two 4096-byte roots and the 128-byte confirmation cap equals the
//! storage marker limit of 8344 bytes.

use std::fmt;

use crate::persisted_intent::{IntentBinding, IntentCodecError};

use super::MIGRATION_MARKER_MAX_FILE_BYTES;
use super::{MIGRATION_INTENT_CONFIRMATION_VERSION, MIGRATION_INTENT_VERSION};

pub const MIGRATION_INTENT_MAGIC: [u8; 8] = *b"NKOMARK\0";
pub const MIGRATION_INTENT_SCHEMA_VERSION: u16 = 1;
pub const MIGRATION_INTENT_KIND_PENDING: u8 = 1;
pub const MIGRATION_INTENT_FLAGS: u8 = 0;
pub const MIGRATION_INTENT_HEADER_BYTES: usize = 12;
pub const MAX_MIGRATION_INTENT_PATH_BYTES: usize = 4096;
pub const MAX_MIGRATION_INTENT_CONFIRMATION_BYTES: usize = 128;

const FIELD_LENGTH_BYTES: usize = 4;

// The record framing plus the largest permitted fields must agree with the
// single marker file-size bound owned by storage.
const _: () = assert!(
    MIGRATION_INTENT_HEADER_BYTES
        + 3 * FIELD_LENGTH_BYTES
        + 2 * MAX_MIGRATION_INTENT_PATH_BYTES
        + MAX_MIGRATION_INTENT_CONFIRMATION_BYTES
        == MIGRATION_MARKER_MAX_FILE_BYTES
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationIntentRecordError {
    RecordTooLong,
    Truncated,
    InvalidMagic,
    UnsupportedSchema,
    UnsupportedKind,
    UnsupportedFlags,
    EmptySource,
    SourceTooLong,
    InvalidSource,
    EmptyTarget,
    TargetTooLong,
    InvalidTarget,
    EmptyConfirmationVersion,
    ConfirmationVersionTooLong,
    UnsupportedConfirmationVersion,
    SourceEqualsTarget,
    LengthOverflow,
    TrailingBytes,
}

impl fmt::Display for MigrationIntentRecordError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::RecordTooLong => "migration intent record exceeds the byte limit",
            Self::Truncated => "migration intent record is truncated",
            Self::InvalidMagic => "migration intent record magic is invalid",
            Self::UnsupportedSchema => "migration intent record schema is unsupported",
            Self::UnsupportedKind => "migration intent record kind is unsupported",
            Self::UnsupportedFlags => "migration intent record flags are unsupported",
            Self::EmptySource => "migration intent record source is empty",
            Self::SourceTooLong => "migration intent record source exceeds the byte limit",
            Self::InvalidSource => "migration intent record source is not a valid raw root path",
            Self::EmptyTarget => "migration intent record target is empty",
            Self::TargetTooLong => "migration intent record target exceeds the byte limit",
            Self::InvalidTarget => "migration intent record target is not a valid raw root path",
            Self::EmptyConfirmationVersion => {
                "migration intent record confirmation version is empty"
            }
            Self::ConfirmationVersionTooLong => {
                "migration intent record confirmation version exceeds the byte limit"
            }
            Self::UnsupportedConfirmationVersion => {
                "migration intent record confirmation version is unsupported"
            }
            Self::SourceEqualsTarget => "migration intent record source equals its target",
            Self::LengthOverflow => "migration intent record field length overflows",
            Self::TrailingBytes => "migration intent record contains trailing bytes",
        })
    }
}

impl std::error::Error for MigrationIntentRecordError {}

/// Raw absolute root path shape shared by source/target: nonempty, absolute,
/// never `/`, no trailing separator, no empty/`.`/`..` segment and no NUL.
pub(super) fn validate_intent_path(bytes: &[u8]) -> bool {
    if bytes.is_empty()
        || bytes.len() > MAX_MIGRATION_INTENT_PATH_BYTES
        || bytes[0] != b'/'
        || bytes == b"/"
        || bytes.ends_with(b"/")
        || bytes.contains(&0)
    {
        return false;
    }
    bytes[1..]
        .split(|byte| *byte == b'/')
        .all(|segment| !segment.is_empty() && segment != b"." && segment != b"..")
}

/// Decoded intent record; Debug exposes only field lengths.
#[derive(Clone, PartialEq, Eq)]
pub struct MigrationIntentRecord {
    source: Vec<u8>,
    target: Vec<u8>,
    confirmation_version: Vec<u8>,
}

impl fmt::Debug for MigrationIntentRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "MigrationIntentRecord(source_len={}, target_len={}, confirmation_len={})",
            self.source.len(),
            self.target.len(),
            self.confirmation_version.len()
        )
    }
}

impl MigrationIntentRecord {
    /// Build a record from parts already validated by the binding; encoding is
    /// deterministic and keeps the caller's raw bytes unchanged.
    pub(super) fn from_validated_parts(
        source: &[u8],
        target: &[u8],
        confirmation_version: &[u8],
    ) -> Self {
        debug_assert!(validate_intent_path(source));
        debug_assert!(validate_intent_path(target));
        debug_assert_ne!(source, target);
        debug_assert_eq!(
            confirmation_version,
            MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes()
        );
        Self {
            source: source.to_vec(),
            target: target.to_vec(),
            confirmation_version: confirmation_version.to_vec(),
        }
    }

    pub fn decode(record: &[u8]) -> Result<Self, MigrationIntentRecordError> {
        // Bound the whole untrusted buffer before reading header fields or
        // field lengths, so an oversized readable slot fails closed.
        if record.len() > MIGRATION_MARKER_MAX_FILE_BYTES {
            return Err(MigrationIntentRecordError::RecordTooLong);
        }
        if record.len() < MIGRATION_INTENT_HEADER_BYTES {
            return Err(MigrationIntentRecordError::Truncated);
        }
        if record[..8] != MIGRATION_INTENT_MAGIC {
            return Err(MigrationIntentRecordError::InvalidMagic);
        }
        let schema = u16::from_be_bytes([record[8], record[9]]);
        if schema != MIGRATION_INTENT_SCHEMA_VERSION {
            return Err(MigrationIntentRecordError::UnsupportedSchema);
        }
        if record[10] != MIGRATION_INTENT_KIND_PENDING {
            return Err(MigrationIntentRecordError::UnsupportedKind);
        }
        if record[11] != MIGRATION_INTENT_FLAGS {
            return Err(MigrationIntentRecordError::UnsupportedFlags);
        }
        let mut cursor = MIGRATION_INTENT_HEADER_BYTES;
        let source = take_source(record, &mut cursor)?;
        let target = take_target(record, &mut cursor)?;
        let confirmation = take_confirmation(record, &mut cursor)?;
        if cursor != record.len() {
            return Err(MigrationIntentRecordError::TrailingBytes);
        }
        if !validate_intent_path(source) {
            return Err(MigrationIntentRecordError::InvalidSource);
        }
        if !validate_intent_path(target) {
            return Err(MigrationIntentRecordError::InvalidTarget);
        }
        if source == target {
            return Err(MigrationIntentRecordError::SourceEqualsTarget);
        }
        if confirmation != MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes() {
            return Err(MigrationIntentRecordError::UnsupportedConfirmationVersion);
        }
        Ok(Self {
            source: source.to_vec(),
            target: target.to_vec(),
            confirmation_version: confirmation.to_vec(),
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut record = Vec::with_capacity(
            MIGRATION_INTENT_HEADER_BYTES
                + 3 * FIELD_LENGTH_BYTES
                + self.source.len()
                + self.target.len()
                + self.confirmation_version.len(),
        );
        record.extend_from_slice(&MIGRATION_INTENT_MAGIC);
        record.extend_from_slice(&MIGRATION_INTENT_SCHEMA_VERSION.to_be_bytes());
        record.push(MIGRATION_INTENT_KIND_PENDING);
        record.push(MIGRATION_INTENT_FLAGS);
        for field in [
            self.source.as_slice(),
            self.target.as_slice(),
            self.confirmation_version.as_slice(),
        ] {
            let length = u32::try_from(field.len()).expect("validated field length fits u32");
            record.extend_from_slice(&length.to_be_bytes());
            record.extend_from_slice(field);
        }
        record
    }

    pub fn source(&self) -> &[u8] {
        &self.source
    }

    pub fn target(&self) -> &[u8] {
        &self.target
    }

    pub fn confirmation_version(&self) -> &[u8] {
        &self.confirmation_version
    }

    /// Rebuild the shared `IntentBinding` shape for byte-for-byte comparison
    /// against a checked binding; never grants authority by itself.
    pub fn to_intent_binding(&self) -> Result<IntentBinding, IntentCodecError> {
        IntentBinding::new(
            &self.source,
            &self.target,
            MIGRATION_INTENT_VERSION.as_bytes(),
            &self.confirmation_version,
        )
    }
}

fn take_length(record: &[u8], cursor: &mut usize) -> Result<usize, MigrationIntentRecordError> {
    let end = cursor
        .checked_add(FIELD_LENGTH_BYTES)
        .ok_or(MigrationIntentRecordError::LengthOverflow)?;
    let raw = record
        .get(*cursor..end)
        .ok_or(MigrationIntentRecordError::Truncated)?;
    *cursor = end;
    let length = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]);
    usize::try_from(length).map_err(|_| MigrationIntentRecordError::LengthOverflow)
}

fn take_slice<'a>(
    record: &'a [u8],
    cursor: &mut usize,
    length: usize,
) -> Result<&'a [u8], MigrationIntentRecordError> {
    let end = cursor
        .checked_add(length)
        .ok_or(MigrationIntentRecordError::LengthOverflow)?;
    let bytes = record
        .get(*cursor..end)
        .ok_or(MigrationIntentRecordError::Truncated)?;
    *cursor = end;
    Ok(bytes)
}

fn take_source<'a>(
    record: &'a [u8],
    cursor: &mut usize,
) -> Result<&'a [u8], MigrationIntentRecordError> {
    let length = take_length(record, cursor)?;
    if length == 0 {
        return Err(MigrationIntentRecordError::EmptySource);
    }
    if length > MAX_MIGRATION_INTENT_PATH_BYTES {
        return Err(MigrationIntentRecordError::SourceTooLong);
    }
    take_slice(record, cursor, length)
}

fn take_target<'a>(
    record: &'a [u8],
    cursor: &mut usize,
) -> Result<&'a [u8], MigrationIntentRecordError> {
    let length = take_length(record, cursor)?;
    if length == 0 {
        return Err(MigrationIntentRecordError::EmptyTarget);
    }
    if length > MAX_MIGRATION_INTENT_PATH_BYTES {
        return Err(MigrationIntentRecordError::TargetTooLong);
    }
    take_slice(record, cursor, length)
}

fn take_confirmation<'a>(
    record: &'a [u8],
    cursor: &mut usize,
) -> Result<&'a [u8], MigrationIntentRecordError> {
    let length = take_length(record, cursor)?;
    if length == 0 {
        return Err(MigrationIntentRecordError::EmptyConfirmationVersion);
    }
    if length > MAX_MIGRATION_INTENT_CONFIRMATION_BYTES {
        return Err(MigrationIntentRecordError::ConfirmationVersionTooLong);
    }
    take_slice(record, cursor, length)
}
