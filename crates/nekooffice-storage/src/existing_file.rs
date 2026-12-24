//! Pure DTO and read-only port for NKO-101/102/103 "check an existing saved
//! target against its creation baseline".
//!
//! The check never writes, creates temporary files, renames or fsyncs. It
//! reports only a finite comparison/refusal outcome; no successful replacement
//! variant exists. The platform adapter owns all filesystem IO.

use std::fmt;

use crate::selected_file::{CancelFlag, CreatedFileBaseline, SelectedFileTarget};

pub const MAX_EXISTING_FILE_BYTES: usize = 8_388_608;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExistingFileCheckRequestError {
    ZeroAttempt,
}

impl fmt::Display for ExistingFileCheckRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ExistingFileCheckRequestError {}

/// Immutable request for one read-only existing-target check. Debug exposes
/// only lengths and the attempt number, never the raw path or baseline values.
#[derive(Clone, PartialEq, Eq)]
pub struct ExistingFileCheckRequest {
    target: SelectedFileTarget,
    baseline: CreatedFileBaseline,
    attempt: u64,
}

impl fmt::Debug for ExistingFileCheckRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "ExistingFileCheckRequest(attempt={}, target_len={}, baseline_identity_len={}, baseline_content_len={})",
            self.attempt,
            self.target.as_os_str().as_encoded_bytes().len(),
            self.baseline.identity().0.len(),
            self.baseline.content().0.len()
        )
    }
}

impl ExistingFileCheckRequest {
    pub fn new(
        target: SelectedFileTarget,
        baseline: CreatedFileBaseline,
        attempt: u64,
    ) -> Result<Self, ExistingFileCheckRequestError> {
        if attempt == 0 {
            return Err(ExistingFileCheckRequestError::ZeroAttempt);
        }
        Ok(Self {
            target,
            baseline,
            attempt,
        })
    }

    pub fn target(&self) -> &SelectedFileTarget {
        &self.target
    }

    pub fn baseline(&self) -> &CreatedFileBaseline {
        &self.baseline
    }

    pub fn attempt(&self) -> u64 {
        self.attempt
    }
}

/// Finite read-only comparison/refusal outcomes. Deliberately contains no
/// `Replaced`, `Overwritten` or `Unconfirmed` variant: this port cannot publish
/// or modify the target and must never report a successful overwrite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExistingFileCheckOutcome {
    MatchesBaseline,
    Changed,
    Missing,
    Unsafe,
    ParentMissing,
    ParentNotDirectory,
    UnsafePath,
    PermissionDenied,
    Unsupported,
    Unavailable,
    Cancelled,
    Failed,
}

impl fmt::Display for ExistingFileCheckOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ExistingFileCheckOutcome {}

/// Injected read-only existing-target adapter. `&self` keeps no shared
/// transaction in storage; cancellation is a pure atomic flag checked by the
/// adapter at its read boundaries.
pub trait ExistingFileCheckPort: Send + Sync {
    fn check_existing(
        &self,
        request: &ExistingFileCheckRequest,
        cancel: &CancelFlag,
    ) -> ExistingFileCheckOutcome;
}
