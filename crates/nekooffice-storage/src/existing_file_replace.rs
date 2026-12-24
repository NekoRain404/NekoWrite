//! Pure DTO and injected port for guarded replacement of one already-bound
//! Markdown file.
//!
//! The request carries the validated target, its last verified baseline,
//! bounded candidate bytes and a non-zero caller attempt. The port is an
//! injected adapter boundary; no filesystem IO, temporary-file handling,
//! rename policy or history logic lives here. The default adapter method is
//! fail-closed (`Unavailable`) so an unimplemented fake can never forge a
//! successful replacement.

use std::fmt;

use crate::selected_file::{CancelFlag, CreatedFileBaseline, SelectedFileTarget};

pub const MAX_EXISTING_FILE_REPLACE_BYTES: usize = 8_388_608;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExistingFileReplaceRequestError {
    AttemptZero,
    TooLarge,
}

impl fmt::Display for ExistingFileReplaceRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ExistingFileReplaceRequestError {}

/// Immutable guarded-replacement request. Debug exposes only the attempt and
/// lengths, never the raw path, baseline values or note bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct ExistingFileReplaceRequest {
    target: SelectedFileTarget,
    baseline: CreatedFileBaseline,
    bytes: Vec<u8>,
    attempt: u64,
}

impl fmt::Debug for ExistingFileReplaceRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "ExistingFileReplaceRequest(attempt={}, target_len={}, baseline_identity_len={}, baseline_content_len={}, bytes_len={})",
            self.attempt,
            self.target.as_os_str().as_encoded_bytes().len(),
            self.baseline.identity().0.len(),
            self.baseline.content().0.len(),
            self.bytes.len()
        )
    }
}

impl ExistingFileReplaceRequest {
    pub fn new(
        target: SelectedFileTarget,
        baseline: CreatedFileBaseline,
        bytes: Vec<u8>,
        attempt: u64,
    ) -> Result<Self, ExistingFileReplaceRequestError> {
        if attempt == 0 {
            return Err(ExistingFileReplaceRequestError::AttemptZero);
        }
        if bytes.len() > MAX_EXISTING_FILE_REPLACE_BYTES {
            return Err(ExistingFileReplaceRequestError::TooLarge);
        }
        Ok(Self {
            target,
            baseline,
            bytes,
            attempt,
        })
    }

    pub fn target(&self) -> &SelectedFileTarget {
        &self.target
    }

    pub fn baseline(&self) -> &CreatedFileBaseline {
        &self.baseline
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn attempt(&self) -> u64 {
        self.attempt
    }
}

/// Finite guarded-replacement outcomes. `Replaced` is the only success and
/// must carry the verified post-publish baseline; `Unknown` is never a
/// success and carries no claim that the old file remains unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExistingFileReplaceOutcome {
    Replaced { baseline: CreatedFileBaseline },
    Changed,
    Missing,
    Unsafe,
    UnsafeMetadata,
    UnsafeParent,
    ParentMissing,
    ParentNotDirectory,
    UnsafePath,
    PermissionDenied,
    Unsupported,
    Unavailable,
    Cancelled,
    RecoveryFailed,
    StageFailed,
    Failed,
    Unknown,
}

impl fmt::Display for ExistingFileReplaceOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ExistingFileReplaceOutcome {}

/// Injected replacement adapter. `&self` keeps no shared mutable transaction
/// in storage; cancellation is a pure atomic flag checked by the adapter at
/// its command boundaries. The default returns `Unavailable` and never
/// claims a write.
pub trait ExistingFileReplacePort: Send + Sync {
    fn replace_existing(
        &self,
        _request: &ExistingFileReplaceRequest,
        _cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        ExistingFileReplaceOutcome::Unavailable
    }
}
