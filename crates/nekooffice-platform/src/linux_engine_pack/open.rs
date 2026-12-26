//! Root lexical policy, constrained root open and directory validation.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use rustix::fs::{CWD, FileType, Mode, OFlags, ResolveFlags, fstat, openat2};
use rustix::io::Errno;

use super::Point;
use super::error::LinuxEnginePackOpenError;
use super::relative_file;
use super::seam;

/// Open the package root exactly once. `RESOLVE_BENEATH` is deliberately
/// omitted: the input is an absolute path and `BENEATH` rejects absolute
/// paths outright. `NO_XDEV` is also omitted because a package root may live
/// on its own mount. No fallback open may run when `openat2` is unsupported.
pub(super) fn open_root(root: &OsStr) -> Result<OwnedFd, LinuxEnginePackOpenError> {
    let opened = seam::errno(Point::RootOpen, || {
        openat2(
            CWD,
            root,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
            ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
        )
    });
    opened.map_err(map_root_open)
}

/// Validate an already-owned directory descriptor for `from_directory`.
/// The descriptor is consumed by the caller even when validation fails.
pub(super) fn validate_directory(root: &OwnedFd) -> Result<(), LinuxEnginePackOpenError> {
    let stat = seam::errno(Point::RootFstat, || fstat(root))
        .map_err(|_| LinuxEnginePackOpenError::RootUnavailable)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
        return Err(LinuxEnginePackOpenError::RootNotDirectory);
    }
    Ok(())
}

pub(super) fn map_root_open(error: Errno) -> LinuxEnginePackOpenError {
    match error {
        Errno::NOENT => LinuxEnginePackOpenError::RootMissing,
        Errno::NOTDIR => LinuxEnginePackOpenError::RootNotDirectory,
        Errno::LOOP => LinuxEnginePackOpenError::RootUnsafePath,
        Errno::ACCESS | Errno::PERM => LinuxEnginePackOpenError::RootPermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => LinuxEnginePackOpenError::RootUnsupported,
        _ => LinuxEnginePackOpenError::RootUnavailable,
    }
}

pub(super) fn valid_root(root: &OsStr) -> bool {
    relative_file::valid_root_bytes(relative_file::root_bytes(root))
}
