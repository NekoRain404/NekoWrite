//! Pure DTO and port for NKO-101/103 "save a copy as a new file".
//!
//! `SelectedFileTarget` validates one raw absolute single-file path and its
//! `.md`/`.mdx` leaf without normalizing bytes. `SelectedFileWriteRequest`
//! bounds the immutable note bytes and requires a non-zero caller attempt.
//! `SelectedFilePort` is an injected adapter boundary; no filesystem IO,
//! path resolution or overwrite policy lives here. The port is create-only:
//! it never overwrites, follows links or creates parents.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use crate::{Fingerprint, TargetIdentity};

pub use crate::fresh_root::CancelFlag;

pub const MAX_SELECTED_FILE_BYTES: usize = 8_388_608;
pub const MAX_SELECTED_FILE_NAME_BYTES: usize = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedFileTargetError {
    Empty,
    NulByte,
    Relative,
    RootPath,
    TrailingSeparator,
    EmptySegment,
    CurrentDirectory,
    ParentDirectory,
    LeafTooLong,
    InvalidLeafEncoding,
    UnsupportedExtension,
}

impl fmt::Display for SelectedFileTargetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SelectedFileTargetError {}

fn supported_extension(leaf: &str) -> bool {
    supported_extension_in(leaf, &["md", "mdx"])
}

fn supported_tex_extension(leaf: &str) -> bool {
    supported_extension_in(leaf, &["tex"])
}

fn supported_extension_in(leaf: &str, allowed: &[&str]) -> bool {
    let Some((_, extension)) = leaf.rsplit_once('.') else {
        return false;
    };
    allowed
        .iter()
        .any(|allowed| extension.eq_ignore_ascii_case(allowed))
}

/// Validated raw absolute single-file path with a UTF-8 `.md`/`.mdx` or `.tex`
/// leaf depending on the explicit constructor. `new` preserves the Note
/// policy; `new_tex` accepts only `.tex`.
/// Debug reports only lengths and never the raw path bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct SelectedFileTarget {
    raw: OsString,
    parent: OsString,
    leaf: String,
}

impl fmt::Debug for SelectedFileTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SelectedFileTarget(raw_len={}, parent_len={}, leaf_len={})",
            self.raw.as_bytes().len(),
            self.parent.as_bytes().len(),
            self.leaf.len()
        )
    }
}

impl SelectedFileTarget {
    /// Validate raw path bytes before any normalization: absolute, not `/`,
    /// no NUL, no trailing separator, no empty/`.`/`..` segment, a single-segment
    /// UTF-8 leaf of at most 255 bytes, and a `.md`/`.mdx` final extension
    /// (ASCII case-insensitive).
    pub fn new(raw: impl Into<OsString>) -> Result<Self, SelectedFileTargetError> {
        Self::validate(raw.into(), supported_extension)
    }

    /// Validate a raw absolute single-file path for a new `.tex` target.
    /// Structural rules and errors are identical to [`Self::new`]; only the
    /// final extension policy differs.
    pub fn new_tex(raw: impl Into<OsString>) -> Result<Self, SelectedFileTargetError> {
        Self::validate(raw.into(), supported_tex_extension)
    }

    /// Validate a raw absolute single-file path for a new `.docx` target.
    pub fn new_docx(raw: impl Into<OsString>) -> Result<Self, SelectedFileTargetError> {
        Self::validate(raw.into(), |leaf| supported_extension_in(leaf, &["docx"]))
    }

    /// Validate a raw absolute single-file path for a new `.odt` target.
    pub fn new_odt(raw: impl Into<OsString>) -> Result<Self, SelectedFileTargetError> {
        Self::validate(raw.into(), |leaf| supported_extension_in(leaf, &["odt"]))
    }

    fn validate(
        raw: OsString,
        extension_allowed: fn(&str) -> bool,
    ) -> Result<Self, SelectedFileTargetError> {
        let bytes = raw.as_bytes();
        if bytes.is_empty() {
            return Err(SelectedFileTargetError::Empty);
        }
        if bytes.contains(&0) {
            return Err(SelectedFileTargetError::NulByte);
        }
        if bytes[0] != b'/' {
            return Err(SelectedFileTargetError::Relative);
        }
        if bytes == b"/" {
            return Err(SelectedFileTargetError::RootPath);
        }
        if bytes.ends_with(b"/") {
            return Err(SelectedFileTargetError::TrailingSeparator);
        }
        for segment in bytes[1..].split(|byte| *byte == b'/') {
            match segment {
                [] => return Err(SelectedFileTargetError::EmptySegment),
                b"." => return Err(SelectedFileTargetError::CurrentDirectory),
                b".." => return Err(SelectedFileTargetError::ParentDirectory),
                _ => {}
            }
        }
        let slash = bytes
            .iter()
            .rposition(|byte| *byte == b'/')
            .ok_or(SelectedFileTargetError::Relative)?;
        let leaf_bytes = &bytes[slash + 1..];
        if leaf_bytes.len() > MAX_SELECTED_FILE_NAME_BYTES {
            return Err(SelectedFileTargetError::LeafTooLong);
        }
        let leaf = std::str::from_utf8(leaf_bytes)
            .map_err(|_| SelectedFileTargetError::InvalidLeafEncoding)?
            .to_owned();
        if !extension_allowed(&leaf) {
            return Err(SelectedFileTargetError::UnsupportedExtension);
        }
        let parent = if slash == 0 {
            OsString::from("/")
        } else {
            OsString::from_vec(bytes[..slash].to_vec())
        };
        Ok(Self { raw, parent, leaf })
    }

    pub fn parent_raw(&self) -> &OsStr {
        &self.parent
    }

    pub fn leaf_str(&self) -> &str {
        &self.leaf
    }

    pub fn as_os_str(&self) -> &OsStr {
        &self.raw
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedFileWriteRequestError {
    ZeroAttempt,
    BytesTooLong,
}

impl fmt::Display for SelectedFileWriteRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SelectedFileWriteRequestError {}

/// Immutable copy request: validated target, bounded bytes and non-zero
/// caller attempt. Debug exposes only lengths and the attempt number.
#[derive(Clone, PartialEq, Eq)]
pub struct SelectedFileWriteRequest {
    target: SelectedFileTarget,
    bytes: Vec<u8>,
    attempt: u64,
}

impl fmt::Debug for SelectedFileWriteRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SelectedFileWriteRequest(attempt={}, bytes_len={}, target_len={})",
            self.attempt,
            self.bytes.len(),
            self.target.as_os_str().as_bytes().len()
        )
    }
}

impl SelectedFileWriteRequest {
    pub fn new(
        target: SelectedFileTarget,
        bytes: impl Into<Vec<u8>>,
        attempt: u64,
    ) -> Result<Self, SelectedFileWriteRequestError> {
        if attempt == 0 {
            return Err(SelectedFileWriteRequestError::ZeroAttempt);
        }
        let bytes = bytes.into();
        if bytes.len() > MAX_SELECTED_FILE_BYTES {
            return Err(SelectedFileWriteRequestError::BytesTooLong);
        }
        Ok(Self {
            target,
            bytes,
            attempt,
        })
    }

    pub fn target(&self) -> &SelectedFileTarget {
        &self.target
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn attempt(&self) -> u64 {
        self.attempt
    }
}

/// Finite create-only port outcomes; no path, OS error or note content payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedFileWriteOutcome {
    Created,
    TargetExists,
    TargetConflict,
    Cancelled,
    Failed,
    Unconfirmed,
    ParentMissing,
    ParentNotDirectory,
    UnsafePath,
    PermissionDenied,
    Unsupported,
    Unavailable,
}

impl fmt::Display for SelectedFileWriteOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for SelectedFileWriteOutcome {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreatedFileBaselineError {
    EmptyIdentity,
    EmptyContent,
}

impl fmt::Display for CreatedFileBaselineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for CreatedFileBaselineError {}

/// Confirmed identity and content fingerprint of a newly created file.
/// Values are opaque and compared only; Debug reports lengths without raw
/// paths, hashes or content.
#[derive(Clone, PartialEq, Eq)]
pub struct CreatedFileBaseline {
    identity: TargetIdentity,
    content: Fingerprint,
}

impl fmt::Debug for CreatedFileBaseline {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "CreatedFileBaseline(identity_len={}, content_len={})",
            self.identity.0.len(),
            self.content.0.len()
        )
    }
}

impl CreatedFileBaseline {
    pub fn new(
        identity: TargetIdentity,
        content: Fingerprint,
    ) -> Result<Self, CreatedFileBaselineError> {
        if identity.0.is_empty() {
            return Err(CreatedFileBaselineError::EmptyIdentity);
        }
        if content.0.is_empty() {
            return Err(CreatedFileBaselineError::EmptyContent);
        }
        Ok(Self { identity, content })
    }

    pub fn identity(&self) -> &TargetIdentity {
        &self.identity
    }

    pub fn content(&self) -> &Fingerprint {
        &self.content
    }
}

/// Result of a create-with-baseline attempt. Exactly one of a baseline
/// (Created) or a not-created outcome is present; external callers cannot
/// construct a malformed value or a baseline-free Created.
#[derive(Clone, PartialEq, Eq)]
pub struct SelectedFileCreation {
    created: Option<CreatedFileBaseline>,
    not_created: Option<SelectedFileWriteOutcome>,
}

impl fmt::Debug for SelectedFileCreation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SelectedFileCreation(created={}, outcome={:?})",
            self.created.is_some(),
            self.not_created
        )
    }
}

impl SelectedFileCreation {
    pub fn created(baseline: CreatedFileBaseline) -> Self {
        Self {
            created: Some(baseline),
            not_created: None,
        }
    }

    pub fn not_created(outcome: SelectedFileWriteOutcome) -> Self {
        let outcome = if outcome == SelectedFileWriteOutcome::Created {
            SelectedFileWriteOutcome::Unconfirmed
        } else {
            outcome
        };
        Self {
            created: None,
            not_created: Some(outcome),
        }
    }

    pub fn created_baseline(&self) -> Option<&CreatedFileBaseline> {
        self.created.as_ref()
    }

    pub fn not_created_outcome(&self) -> Option<SelectedFileWriteOutcome> {
        self.not_created
    }
}

/// Injected create-only selected-file adapter; `&self` keeps no shared
/// transaction in storage and cancellation is a pure atomic flag checked by
/// the adapter at its command boundaries. The baseline method defaults to a
/// fail-closed `Unavailable` result so older implementations cannot forge a
/// creation baseline.
pub trait SelectedFilePort: Send + Sync {
    fn write_new_file(
        &self,
        request: &SelectedFileWriteRequest,
        cancel: &CancelFlag,
    ) -> SelectedFileWriteOutcome;

    fn write_new_file_with_baseline(
        &self,
        _request: &SelectedFileWriteRequest,
        _cancel: &CancelFlag,
    ) -> SelectedFileCreation {
        SelectedFileCreation::not_created(SelectedFileWriteOutcome::Unavailable)
    }
}
