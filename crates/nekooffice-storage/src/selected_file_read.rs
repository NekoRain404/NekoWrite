//! Pure DTO and read-only port for NKO-101/103 "open one existing Markdown
//! file as a disk-backed session".
//!
//! The port reads one explicitly selected file into bounded immutable bytes
//! together with a stable object identity and the same creation baseline type
//! used by the existing-file check. It never writes, creates temporary files,
//! renames, fsyncs or records history. The platform adapter owns filesystem IO.

use std::fmt;

use crate::TargetIdentity;
use crate::selected_file::{
    CancelFlag, CreatedFileBaseline, MAX_SELECTED_FILE_BYTES, SelectedFileTarget,
};

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SelectedFileObjectId {
    identity: TargetIdentity,
}

impl fmt::Debug for SelectedFileObjectId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SelectedFileObjectId(identity_len={})",
            self.identity.0.len()
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedFileObjectIdError {
    EmptyIdentity,
}

impl fmt::Display for SelectedFileObjectIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SelectedFileObjectIdError {}

impl SelectedFileObjectId {
    /// Construct from the complete target identity/stat signature. The full
    /// identity is used rather than a dev/ino pair so an inode reused with
    /// different metadata cannot be mistaken for the same object.
    pub fn new(identity: TargetIdentity) -> Result<Self, SelectedFileObjectIdError> {
        if identity.0.is_empty() {
            return Err(SelectedFileObjectIdError::EmptyIdentity);
        }
        Ok(Self { identity })
    }

    pub fn identity(&self) -> &TargetIdentity {
        &self.identity
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedFileReadRequestError {
    ZeroAttempt,
}

impl fmt::Display for SelectedFileReadRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SelectedFileReadRequestError {}

/// One explicit read request. Debug exposes only lengths and the attempt.
#[derive(Clone, PartialEq, Eq)]
pub struct SelectedFileReadRequest {
    target: SelectedFileTarget,
    attempt: u64,
}

impl fmt::Debug for SelectedFileReadRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SelectedFileReadRequest(attempt={}, target_len={})",
            self.attempt,
            self.target.as_os_str().as_encoded_bytes().len()
        )
    }
}

impl SelectedFileReadRequest {
    pub fn new(
        target: SelectedFileTarget,
        attempt: u64,
    ) -> Result<Self, SelectedFileReadRequestError> {
        if attempt == 0 {
            return Err(SelectedFileReadRequestError::ZeroAttempt);
        }
        Ok(Self { target, attempt })
    }

    pub fn target(&self) -> &SelectedFileTarget {
        &self.target
    }

    pub fn attempt(&self) -> u64 {
        self.attempt
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedFileReadSnapshotError {
    BytesTooLong,
    EmptyObject,
    ObjectBaselineMismatch,
}

impl fmt::Display for SelectedFileReadSnapshotError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SelectedFileReadSnapshotError {}

/// Stable bytes, complete object identity and baseline of one opened file.
/// Fields stay private so callers cannot pair bytes with a different identity
/// or forge an over-limit snapshot.
#[derive(Clone, PartialEq, Eq)]
pub struct SelectedFileReadSnapshot {
    bytes: Vec<u8>,
    object: SelectedFileObjectId,
    baseline: CreatedFileBaseline,
}

impl fmt::Debug for SelectedFileReadSnapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SelectedFileReadSnapshot(bytes_len={}, object_len={}, baseline_identity_len={}, baseline_content_len={})",
            self.bytes.len(),
            self.object.identity().0.len(),
            self.baseline.identity().0.len(),
            self.baseline.content().0.len()
        )
    }
}

impl SelectedFileReadSnapshot {
    pub fn new(
        bytes: Vec<u8>,
        object: SelectedFileObjectId,
        baseline: CreatedFileBaseline,
    ) -> Result<Self, SelectedFileReadSnapshotError> {
        if bytes.len() > MAX_SELECTED_FILE_BYTES {
            return Err(SelectedFileReadSnapshotError::BytesTooLong);
        }
        if object.identity().0.is_empty() {
            return Err(SelectedFileReadSnapshotError::EmptyObject);
        }
        if object.identity() != baseline.identity() {
            return Err(SelectedFileReadSnapshotError::ObjectBaselineMismatch);
        }
        Ok(Self {
            bytes,
            object,
            baseline,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn object(&self) -> &SelectedFileObjectId {
        &self.object
    }

    pub fn baseline(&self) -> &CreatedFileBaseline {
        &self.baseline
    }
}

/// Finite outcomes of one read-only open. No successful write/replacement or
/// unconfirmed-write variant exists: this port cannot publish anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectedFileReadOutcome {
    Read(SelectedFileReadSnapshot),
    Missing,
    Unsafe,
    UnsafePath,
    ParentMissing,
    ParentNotDirectory,
    TooLarge,
    Changed,
    PermissionDenied,
    Unsupported,
    Cancelled,
    Unavailable,
    Failed,
}

impl fmt::Display for SelectedFileReadOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SelectedFileReadOutcome {}

/// Injected read-only single-file adapter. `&self` keeps no shared transaction
/// state; cancellation is checked at the adapter's read boundaries.
pub trait SelectedFileReadPort: Send + Sync {
    fn read_existing_file(
        &self,
        request: &SelectedFileReadRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileReadOutcome;
}
