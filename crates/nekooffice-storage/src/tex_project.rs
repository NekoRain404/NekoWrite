//! Pure DTO and read-only port for the NKO-106/107/119 TeX project folder
//! baseline. No filesystem IO, path resolution or authority lives here; the
//! platform adapter supplies every OS result. All paths are raw bytes and are
//! never canonicalized or normalized. Debug output reports lengths only.

use std::fmt;
use std::os::unix::ffi::OsStrExt;

mod path;
pub mod tree;
pub use path::{
    TexProjectRelativePath, TexProjectRelativePathError, TexProjectRootIdentity,
    TexProjectRootPath, TexProjectRootPathError,
};

pub use tree::{
    TEX_PROJECT_MAX_DEPTH, TEX_PROJECT_MAX_ENTRIES, TEX_PROJECT_MAX_ENTRY_NAME_BYTES,
    TEX_PROJECT_MAX_SCANNED_ENTRIES, TEX_PROJECT_MAX_SIGNATURE_BYTES,
    TEX_PROJECT_MAX_TOTAL_NAME_BYTES, TexProjectEntryKind, TexProjectEntryName,
    TexProjectEntryNameError, TexProjectFileSignature, TexProjectFileSignatureError,
    TexProjectLookup, TexProjectNode, TexProjectNodeError, TexProjectTree, TexProjectTreeError,
    TexProjectTruncation,
};

use crate::fresh_root::CancelFlag;
use crate::selected_file::CreatedFileBaseline;

pub const TEX_PROJECT_CONFIG_LEAF: &str = "nekooffice.toml";
pub const TEX_PROJECT_EXCLUDED_NAMES: &[&str] = &[".nekooffice", ".git", "node_modules", "target"];
pub const TEX_PROJECT_MAX_CONFIG_BYTES: usize = 65_536;
pub const TEX_PROJECT_MAX_MAIN_BYTES: usize = 8_388_608;
pub const TEX_PROJECT_MAX_RELATIVE_PATH_BYTES: usize = 4096;

macro_rules! finite_error {
    ($name:ty) => {
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{self:?}")
            }
        }
        impl std::error::Error for $name {}
    };
}

#[derive(Clone, PartialEq, Eq)]
pub struct TexProjectConfigBytes(Vec<u8>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectConfigBytesError {
    TooLong,
}
finite_error!(TexProjectConfigBytesError);

impl TexProjectConfigBytes {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Result<Self, TexProjectConfigBytesError> {
        let bytes = bytes.into();
        if bytes.len() > TEX_PROJECT_MAX_CONFIG_BYTES {
            return Err(TexProjectConfigBytesError::TooLong);
        }
        Ok(Self(bytes))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for TexProjectConfigBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TexProjectConfigBytes(len={})", self.0.len())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TexProjectConfigRead {
    Absent,
    Present(TexProjectConfigBytes),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TexProjectSnapshot {
    root: TexProjectRootIdentity,
    tree: TexProjectTree,
    config: TexProjectConfigRead,
}

impl TexProjectSnapshot {
    pub fn new(
        root: TexProjectRootIdentity,
        tree: TexProjectTree,
        config: TexProjectConfigRead,
    ) -> Self {
        Self { root, tree, config }
    }

    pub fn root_identity(&self) -> TexProjectRootIdentity {
        self.root
    }

    pub fn tree(&self) -> &TexProjectTree {
        &self.tree
    }

    pub fn config(&self) -> &TexProjectConfigRead {
        &self.config
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct TexProjectSnapshotRequest {
    root: TexProjectRootPath,
    attempt: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectRequestError {
    ZeroAttempt,
    InvalidMainPath,
}
finite_error!(TexProjectRequestError);

impl TexProjectSnapshotRequest {
    pub fn new(root: TexProjectRootPath, attempt: u64) -> Result<Self, TexProjectRequestError> {
        if attempt == 0 {
            return Err(TexProjectRequestError::ZeroAttempt);
        }
        Ok(Self { root, attempt })
    }

    pub fn root(&self) -> &TexProjectRootPath {
        &self.root
    }

    pub fn attempt(&self) -> u64 {
        self.attempt
    }
}

impl fmt::Debug for TexProjectSnapshotRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TexProjectSnapshotRequest(attempt={}, root_len={})",
            self.attempt,
            self.root.as_os_str().as_bytes().len()
        )
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct TexProjectMainRequest {
    root: TexProjectRootPath,
    expected_root: TexProjectRootIdentity,
    relative: TexProjectRelativePath,
    expected_size: u64,
    expected_signature: TexProjectFileSignature,
    attempt: u64,
}

impl TexProjectMainRequest {
    pub fn new(
        root: TexProjectRootPath,
        expected_root: TexProjectRootIdentity,
        relative: TexProjectRelativePath,
        expected_size: u64,
        expected_signature: TexProjectFileSignature,
        attempt: u64,
    ) -> Result<Self, TexProjectRequestError> {
        if attempt == 0 {
            return Err(TexProjectRequestError::ZeroAttempt);
        }
        if !relative.is_tex() {
            return Err(TexProjectRequestError::InvalidMainPath);
        }
        Ok(Self {
            root,
            expected_root,
            relative,
            expected_size,
            expected_signature,
            attempt,
        })
    }

    pub fn root(&self) -> &TexProjectRootPath {
        &self.root
    }

    pub fn expected_root(&self) -> TexProjectRootIdentity {
        self.expected_root
    }

    pub fn relative(&self) -> &TexProjectRelativePath {
        &self.relative
    }

    pub fn expected_size(&self) -> u64 {
        self.expected_size
    }

    pub fn expected_signature(&self) -> &TexProjectFileSignature {
        &self.expected_signature
    }

    pub fn attempt(&self) -> u64 {
        self.attempt
    }
}

impl fmt::Debug for TexProjectMainRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TexProjectMainRequest(attempt={}, root_len={}, relative_len={}, size={}, signature_len={})",
            self.attempt,
            self.root.as_os_str().as_bytes().len(),
            self.relative.as_str().len(),
            self.expected_size,
            self.expected_signature.as_str().len()
        )
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct TexProjectMainBytes(Vec<u8>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectMainBytesError {
    TooLong,
}
finite_error!(TexProjectMainBytesError);

impl TexProjectMainBytes {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Result<Self, TexProjectMainBytesError> {
        let bytes = bytes.into();
        if bytes.len() > TEX_PROJECT_MAX_MAIN_BYTES {
            return Err(TexProjectMainBytesError::TooLong);
        }
        Ok(Self(bytes))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for TexProjectMainBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TexProjectMainBytes(len={})", self.0.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectSnapshotRefusal {
    RootMissing,
    RootNotDirectory,
    UnsafePath,
    PermissionDenied,
    Unsupported,
    ConfigTooLarge,
    Cancelled,
    Unavailable,
    Unsafe,
    Changed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TexProjectSnapshotOutcome {
    Snapshot(TexProjectSnapshot),
    Refused(TexProjectSnapshotRefusal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectMainRefusal {
    RootChanged,
    MainMissing,
    MainNotRegular,
    MainUnsafe,
    MainTooLarge,
    Changed,
    PermissionDenied,
    Unsupported,
    Unavailable,
    Cancelled,
}

/// Validated main-file payload paired with the creation baseline recorded from
/// the same read-only observation. Debug exposes lengths only.
#[derive(Clone, PartialEq, Eq)]
pub struct TexProjectMainFile {
    bytes: TexProjectMainBytes,
    baseline: CreatedFileBaseline,
}

impl TexProjectMainFile {
    pub fn new(bytes: TexProjectMainBytes, baseline: CreatedFileBaseline) -> Self {
        Self { bytes, baseline }
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.bytes()
    }

    pub fn baseline(&self) -> &CreatedFileBaseline {
        &self.baseline
    }
}

impl fmt::Debug for TexProjectMainFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TexProjectMainFile(bytes_len={}, baseline={:?})",
            self.bytes.bytes().len(),
            self.baseline
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TexProjectMainOutcome {
    Main(TexProjectMainFile),
    Refused(TexProjectMainRefusal),
}

pub trait TexProjectPort: Send + Sync {
    fn read_snapshot(
        &self,
        request: &TexProjectSnapshotRequest,
        cancel: &CancelFlag,
    ) -> TexProjectSnapshotOutcome;

    fn read_main(
        &self,
        request: &TexProjectMainRequest,
        cancel: &CancelFlag,
    ) -> TexProjectMainOutcome;
}
