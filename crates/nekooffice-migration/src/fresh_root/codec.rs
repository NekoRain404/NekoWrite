//! Bounded byte codec for the NKO-129 fresh-root record.
//!
//! Layout is fixed and unauthenticated: `NKOROOT\0` (8 bytes), u16BE schema
//! version `1`, kind `1` (fresh_empty), flags `0`, u32BE target length, raw
//! absolute target bytes and exact EOF. The 16-byte header plus a target of at
//! most 4096 bytes caps the record at 4112 bytes; decode rejects anything over
//! 4112 (including the 4113-byte read cap) before touching fields or slices.

use std::fmt;

use nekooffice_storage::fresh_root::{
    MAX_ROOT_RECORD_BYTES, MAX_ROOT_RECORD_TARGET_BYTES, MIN_ROOT_RECORD_TARGET_BYTES,
};

pub const ROOT_RECORD_MAGIC: [u8; 8] = *b"NKOROOT\0";
pub const ROOT_RECORD_SCHEMA_VERSION: u16 = 1;
pub const ROOT_RECORD_KIND_FRESH_EMPTY: u8 = 1;
pub const ROOT_RECORD_FLAGS: u8 = 0;
pub const ROOT_RECORD_HEADER_BYTES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootRecordError {
    RecordTooLong,
    Truncated,
    InvalidMagic,
    UnsupportedVersion,
    UnsupportedKind,
    UnsupportedFlags,
    EmptyTarget,
    TargetTooLong,
    InvalidTarget,
    TrailingBytes,
}

impl fmt::Display for RootRecordError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::RecordTooLong => "fresh root record exceeds the byte limit",
            Self::Truncated => "fresh root record is truncated",
            Self::InvalidMagic => "fresh root record magic is invalid",
            Self::UnsupportedVersion => "fresh root record version is unsupported",
            Self::UnsupportedKind => "fresh root record kind is unsupported",
            Self::UnsupportedFlags => "fresh root record flags are unsupported",
            Self::EmptyTarget => "fresh root record target is empty",
            Self::TargetTooLong => "fresh root record target exceeds the byte limit",
            Self::InvalidTarget => "fresh root record target is not an absolute raw path",
            Self::TrailingBytes => "fresh root record contains trailing bytes",
        })
    }
}

impl std::error::Error for RootRecordError {}

/// Decoded fresh-root record; Debug exposes only the target length.
#[derive(Clone, PartialEq, Eq)]
pub struct RootRecord {
    target: Vec<u8>,
}

impl fmt::Debug for RootRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "RootRecord(target_len={})", self.target.len())
    }
}

impl RootRecord {
    pub fn fresh_empty(target: impl AsRef<[u8]>) -> Result<Self, RootRecordError> {
        let target = target.as_ref();
        validate_target(target)?;
        Ok(Self {
            target: target.to_vec(),
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let length = u32::try_from(self.target.len()).expect("validated target fits u32");
        let mut record = Vec::with_capacity(ROOT_RECORD_HEADER_BYTES + self.target.len());
        record.extend_from_slice(&ROOT_RECORD_MAGIC);
        record.extend_from_slice(&ROOT_RECORD_SCHEMA_VERSION.to_be_bytes());
        record.push(ROOT_RECORD_KIND_FRESH_EMPTY);
        record.push(ROOT_RECORD_FLAGS);
        record.extend_from_slice(&length.to_be_bytes());
        record.extend_from_slice(&self.target);
        record
    }

    pub fn decode(record: &[u8]) -> Result<Self, RootRecordError> {
        // Bound the whole untrusted buffer before reading header fields or
        // computing target slices, so a 4113-byte read cap fails closed.
        if record.len() > MAX_ROOT_RECORD_BYTES {
            return Err(RootRecordError::RecordTooLong);
        }
        if record.len() < ROOT_RECORD_HEADER_BYTES {
            return Err(RootRecordError::Truncated);
        }
        if &record[..8] != ROOT_RECORD_MAGIC.as_slice() {
            return Err(RootRecordError::InvalidMagic);
        }
        let version = u16::from_be_bytes([record[8], record[9]]);
        if version != ROOT_RECORD_SCHEMA_VERSION {
            return Err(RootRecordError::UnsupportedVersion);
        }
        if record[10] != ROOT_RECORD_KIND_FRESH_EMPTY {
            return Err(RootRecordError::UnsupportedKind);
        }
        if record[11] != ROOT_RECORD_FLAGS {
            return Err(RootRecordError::UnsupportedFlags);
        }
        let length = u32::from_be_bytes([record[12], record[13], record[14], record[15]]);
        if length < MIN_ROOT_RECORD_TARGET_BYTES as u32 {
            return Err(RootRecordError::EmptyTarget);
        }
        if length > MAX_ROOT_RECORD_TARGET_BYTES as u32 {
            return Err(RootRecordError::TargetTooLong);
        }
        // Bounded by MAX_ROOT_RECORD_TARGET_BYTES, so conversion and header
        // addition cannot overflow on supported targets.
        let length = usize::try_from(length).expect("bounded target length fits usize");
        let end = ROOT_RECORD_HEADER_BYTES + length;
        if record.len() < end {
            return Err(RootRecordError::Truncated);
        }
        if record.len() > end {
            return Err(RootRecordError::TrailingBytes);
        }
        let target = &record[ROOT_RECORD_HEADER_BYTES..end];
        validate_target(target)?;
        Ok(Self {
            target: target.to_vec(),
        })
    }

    pub fn target_raw(&self) -> &[u8] {
        &self.target
    }

    pub fn schema_version(&self) -> u16 {
        ROOT_RECORD_SCHEMA_VERSION
    }
}

fn validate_target(target: &[u8]) -> Result<(), RootRecordError> {
    if target.is_empty() {
        return Err(RootRecordError::EmptyTarget);
    }
    if target.len() > MAX_ROOT_RECORD_TARGET_BYTES {
        return Err(RootRecordError::TargetTooLong);
    }
    if target[0] != b'/' || target == b"/" || target.ends_with(b"/") || target.contains(&0) {
        return Err(RootRecordError::InvalidTarget);
    }
    for segment in target[1..].split(|byte| *byte == b'/') {
        if segment.is_empty() || matches!(segment, b"." | b"..") {
            return Err(RootRecordError::InvalidTarget);
        }
    }
    Ok(())
}
