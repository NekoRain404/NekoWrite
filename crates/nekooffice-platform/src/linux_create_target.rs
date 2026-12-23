//! Binding a new-file create port inside an existing subdirectory of one
//! caller-authorized root directory (NKO-119 slice).
//!
//! The caller passes the already-authorized root directory handle and a
//! validated relative target. A root-level single-file target keeps using
//! [`LinuxFileCommitPort::from_directory`]; otherwise the existing parent is
//! resolved in one `openat2` call constrained by `RESOLVE_BENEATH |
//! RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS | RESOLVE_NO_XDEV` with
//! `O_RDONLY | O_DIRECTORY | O_CLOEXEC`; any failure is reported and never
//! retried through an unconstrained lookup, so missing directories, symlink
//! components, files posing as parents, mount crossings and kernels without
//! `openat2` all fail closed. Nothing is created or read here; the leaf name
//! is validated again by [`LinuxFileCommitPort::from_directory`].
//!
//! The returned port is bound to the resolved directory object, not to a
//! path: later renames or symlink replacements of the root, parent or any
//! ancestor cannot redirect commits. Only the directory object authorized at
//! bind time is used; the caller confirms the root and target scope when
//! passing them, and this module grants no dynamic vault authorization and
//! does not re-check that scope afterwards.

use std::fmt;
use std::os::fd::OwnedFd;

use nekooffice_storage::paths::RelativeFilePath;
use rustix::fs::{FileType, Mode, OFlags, ResolveFlags, fstat, openat2};

use crate::linux_file_commit::{LinuxFileCommitError, LinuxFileCommitPort};

/// Failure to bind an already-authorized root handle to a relative target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxCreateTargetError {
    /// The caller-provided root handle is not an open directory.
    RootUnavailable,
    /// The existing parent path could not be resolved beneath the root with
    /// the required no-escape, no-symlink, no-mount-crossing guarantees.
    ParentUnavailable,
    /// The leaf name was rejected by the existing create-only adapter.
    InvalidLeafName,
}

impl fmt::Display for LinuxCreateTargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RootUnavailable => {
                write!(f, "authorized root handle is not an open directory")
            }
            Self::ParentUnavailable => {
                write!(
                    f,
                    "existing parent directory could not be resolved beneath the root"
                )
            }
            Self::InvalidLeafName => write!(f, "file name must be one valid path component"),
        }
    }
}

impl std::error::Error for LinuxCreateTargetError {}

/// Bind the existing Linux create-only commit port to the new file named by
/// `target` inside the caller-authorized `root_directory`.
///
/// The root handle is consumed. A target naming a file directly in the root
/// keeps using [`LinuxFileCommitPort::from_directory`]. Otherwise the parent
/// path is resolved once with `openat2` beneath the root with no symlinks, no
/// magic links and no mount crossing; failures never fall back to a
/// component-by-component or path-based open. The leaf still goes through
/// [`LinuxFileCommitPort::from_directory`] validation.
pub fn bind_new_file(
    root_directory: impl Into<OwnedFd>,
    target: &RelativeFilePath,
) -> Result<LinuxFileCommitPort, LinuxCreateTargetError> {
    let root_fd = root_directory.into();
    let root_stat = fstat(&root_fd).map_err(|_| LinuxCreateTargetError::RootUnavailable)?;
    if FileType::from_raw_mode(root_stat.st_mode) != FileType::Directory {
        return Err(LinuxCreateTargetError::RootUnavailable);
    }
    let Some(parent) = target.parent() else {
        return LinuxFileCommitPort::from_directory(root_fd, target.leaf())
            .map_err(|error| map_port_error(error, LinuxCreateTargetError::RootUnavailable));
    };
    // One constrained lookup beneath the caller's authorized root: no
    // symlinks, magic links, mount crossings or `..` escape, and no fallback
    // to component-wise or path-based opens on any failure.
    let parent_fd = openat2(
        &root_fd,
        parent,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH
            | ResolveFlags::NO_SYMLINKS
            | ResolveFlags::NO_MAGICLINKS
            | ResolveFlags::NO_XDEV,
    )
    .map_err(|_| LinuxCreateTargetError::ParentUnavailable)?;
    LinuxFileCommitPort::from_directory(parent_fd, target.leaf())
        .map_err(|error| map_port_error(error, LinuxCreateTargetError::ParentUnavailable))
}

fn map_port_error(
    error: LinuxFileCommitError,
    directory_error: LinuxCreateTargetError,
) -> LinuxCreateTargetError {
    match error {
        LinuxFileCommitError::InvalidFileName => LinuxCreateTargetError::InvalidLeafName,
        LinuxFileCommitError::DirectoryUnavailable => directory_error,
    }
}
