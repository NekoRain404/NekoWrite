//! Pure DTO and port for the NKO-118/129 pending migration intent marker slot.
//!
//! No filesystem access, record parsing or authority lives here. The caller
//! supplies the raw slot base directory; an injected [`MarkerSlotPort`] maps
//! it to a commit port or performs a bounded read-only inspection. Base
//! validation repeats the fresh-root raw rule independently (including the
//! `/` base special case) so `..`, `.`, repeated or trailing separators are
//! never normalized into a different directory later.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::OsStrExt;

use crate::CommitPort;

pub const MIGRATION_MARKER_LEAF: &str = "nekooffice.migration";
pub const MIGRATION_MARKER_MAX_FILE_BYTES: usize = 8344;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerSlotRequestError {
    Empty,
    NulByte,
    Relative,
    CurrentDirectory,
    ParentDirectory,
    EmptySegment,
}

impl fmt::Display for MarkerSlotRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for MarkerSlotRequestError {}

// `/` is allowed; all checks run on raw bytes before any normalization so
// `.`, `..`, repeated or trailing separators cannot be reinterpreted later.
fn validate_base(bytes: &[u8]) -> Result<(), MarkerSlotRequestError> {
    if bytes.is_empty() {
        return Err(MarkerSlotRequestError::Empty);
    }
    if bytes.contains(&0) {
        return Err(MarkerSlotRequestError::NulByte);
    }
    if bytes[0] != b'/' {
        return Err(MarkerSlotRequestError::Relative);
    }
    if bytes == b"/" {
        return Ok(());
    }
    for segment in bytes[1..].split(|byte| *byte == b'/') {
        match segment {
            [] => return Err(MarkerSlotRequestError::EmptySegment),
            b"." => return Err(MarkerSlotRequestError::CurrentDirectory),
            b".." => return Err(MarkerSlotRequestError::ParentDirectory),
            _ => {}
        }
    }
    Ok(())
}

/// Validated raw slot base directory; Debug prints only its byte length.
#[derive(Clone, PartialEq, Eq)]
pub struct MarkerSlotRequest(OsString);

impl MarkerSlotRequest {
    pub fn new(base: impl Into<OsString>) -> Result<Self, MarkerSlotRequestError> {
        let base = base.into();
        validate_base(base.as_bytes())?;
        Ok(Self(base))
    }

    pub fn base(&self) -> &OsStr {
        &self.0
    }
}

impl fmt::Debug for MarkerSlotRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "MarkerSlotRequest(base_len={})",
            self.0.as_bytes().len()
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerFileBytesError {
    TooLong,
}

impl fmt::Display for MarkerFileBytesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for MarkerFileBytesError {}

/// Bounded raw bytes read from the marker slot; Debug never prints content.
#[derive(Clone, PartialEq, Eq)]
pub struct MarkerFileBytes(Vec<u8>);

impl MarkerFileBytes {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Result<Self, MarkerFileBytesError> {
        let bytes = bytes.into();
        if bytes.len() > MIGRATION_MARKER_MAX_FILE_BYTES {
            return Err(MarkerFileBytesError::TooLong);
        }
        Ok(Self(bytes))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for MarkerFileBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "MarkerFileBytes(len={})", self.0.len())
    }
}

/// Read-only slot observation; Debug never exposes marker bytes.
#[derive(Clone, PartialEq, Eq)]
pub enum MarkerInspectOutcome {
    Absent,
    Present(MarkerFileBytes),
}

impl fmt::Debug for MarkerInspectOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Absent => formatter.write_str("Absent"),
            Self::Present(bytes) => formatter.debug_tuple("Present").field(bytes).finish(),
        }
    }
}

/// Finite slot failure reasons; no path, OS error or UI text payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerSlotFailure {
    BaseMissing,
    BaseNotDirectory,
    UnsafePath,
    NotRegular,
    Oversized,
    PermissionDenied,
    Unsupported,
    Unavailable,
}

impl fmt::Display for MarkerSlotFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for MarkerSlotFailure {}

/// Injected marker-slot adapter; `&self` calls keep no shared transaction and
/// the implementation owns every OS effect. Returning a boxed `Send` commit
/// port keeps the bound port movable onto a blocking worker thread.
pub trait MarkerSlotPort: Send + Sync {
    fn bind_commit_port(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure>;

    fn inspect(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<MarkerInspectOutcome, MarkerSlotFailure>;
}
