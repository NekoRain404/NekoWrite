//! Bounded byte encoding for fixture intent records; no filesystem or marker IO.

use std::fmt;

use super::IntentBinding;

pub const MAX_BINDING_FIELD_BYTES: usize = 4096;
pub const MAX_ENCODED_INTENT_BYTES: usize = 5 + 4 * (4 + MAX_BINDING_FIELD_BYTES);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentField {
    Source,
    Target,
    Version,
    Confirmation,
}

impl IntentField {
    pub(super) const ALL: [Self; 4] = [
        Self::Source,
        Self::Target,
        Self::Version,
        Self::Confirmation,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentCodecError {
    EmptyField(IntentField),
    FieldTooLong(IntentField),
    RecordTooLong,
    InvalidMagic,
    UnsupportedVersion,
    Truncated,
    LengthOverflow,
    TrailingBytes,
}

impl fmt::Display for IntentCodecError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyField(field) => write!(formatter, "intent {field:?} is empty"),
            Self::FieldTooLong(field) => {
                write!(formatter, "intent {field:?} exceeds the byte limit")
            }
            Self::RecordTooLong => formatter.write_str("intent record exceeds the byte limit"),
            Self::InvalidMagic => formatter.write_str("intent record magic is invalid"),
            Self::UnsupportedVersion => formatter.write_str("intent record version is unsupported"),
            Self::Truncated => formatter.write_str("intent record is truncated"),
            Self::LengthOverflow => formatter.write_str("intent record length overflows"),
            Self::TrailingBytes => formatter.write_str("intent record contains trailing bytes"),
        }
    }
}

impl std::error::Error for IntentCodecError {}

pub(super) fn validate_field(field: IntentField, bytes: &[u8]) -> Result<(), IntentCodecError> {
    validate_length(field, bytes.len())
}

fn validate_length(field: IntentField, length: usize) -> Result<(), IntentCodecError> {
    if length == 0 {
        return Err(IntentCodecError::EmptyField(field));
    }
    if length > MAX_BINDING_FIELD_BYTES {
        return Err(IntentCodecError::FieldTooLong(field));
    }
    Ok(())
}

pub(super) fn encode(binding: &IntentBinding) -> Vec<u8> {
    let fields = [
        binding.source(),
        binding.target(),
        binding.version(),
        binding.confirmation(),
    ];
    // Only validated bindings reach encoding; four bounded lengths fit u32 and
    // the fixed total bound, independently of platform usize width.
    let length = 5 + fields.iter().map(|bytes| 4 + bytes.len()).sum::<usize>();
    let mut record = Vec::with_capacity(length);
    record.extend_from_slice(b"NKOI\x01");
    for bytes in fields {
        let length = u32::try_from(bytes.len()).expect("validated field length fits u32");
        record.extend_from_slice(&length.to_be_bytes());
        record.extend_from_slice(bytes);
    }
    record
}

fn take<'a>(
    record: &'a [u8],
    cursor: &mut usize,
    length: usize,
) -> Result<&'a [u8], IntentCodecError> {
    let end = cursor
        .checked_add(length)
        .ok_or(IntentCodecError::LengthOverflow)?;
    let bytes = record
        .get(*cursor..end)
        .ok_or(IntentCodecError::Truncated)?;
    *cursor = end;
    Ok(bytes)
}

pub(super) fn decode(record: &[u8]) -> Result<IntentBinding, IntentCodecError> {
    // Bound the entire untrusted record before any allocation or length-driven
    // slice; lengths are checked again before taking each field.
    if record.len() > MAX_ENCODED_INTENT_BYTES {
        return Err(IntentCodecError::RecordTooLong);
    }
    if record.len() < 5 {
        return Err(IntentCodecError::Truncated);
    }
    if &record[..4] != b"NKOI" {
        return Err(IntentCodecError::InvalidMagic);
    }
    if record[4] != 1 {
        return Err(IntentCodecError::UnsupportedVersion);
    }
    let mut cursor = 5usize;
    let mut fields: [&[u8]; 4] = [&[]; 4];
    for (field, slot) in IntentField::ALL.into_iter().zip(fields.iter_mut()) {
        let raw = take(record, &mut cursor, 4)?;
        let length = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]);
        let length = usize::try_from(length).map_err(|_| IntentCodecError::LengthOverflow)?;
        validate_length(field, length)?;
        *slot = take(record, &mut cursor, length)?;
    }
    if cursor != record.len() {
        return Err(IntentCodecError::TrailingBytes);
    }
    IntentBinding::new(fields[0], fields[1], fields[2], fields[3])
}
