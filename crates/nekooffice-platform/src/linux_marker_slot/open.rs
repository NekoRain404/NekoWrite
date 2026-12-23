//! One-shot constrained base open and the frozen errno classification.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use nekooffice_storage::migration_marker::MarkerSlotFailure;
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
use rustix::io::Errno;

/// Frozen errno mapping shared by both port operations. Everything not named
/// here is `Unavailable`, including resource exhaustion and IO errors.
pub(super) fn classify_open_error(error: Errno) -> MarkerSlotFailure {
    match error {
        Errno::NOENT => MarkerSlotFailure::BaseMissing,
        Errno::NOTDIR => MarkerSlotFailure::BaseNotDirectory,
        Errno::LOOP => MarkerSlotFailure::UnsafePath,
        Errno::ACCESS | Errno::PERM => MarkerSlotFailure::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => MarkerSlotFailure::Unsupported,
        _ => MarkerSlotFailure::Unavailable,
    }
}

/// Perform the constrained open. Symlinks and magic links anywhere in the
/// absolute path fail with `ELOOP`; mount crossings stay allowed because a
/// separate data home mount is ordinary. There is no fallback path.
pub(super) fn raw_openat2(base: &OsStr) -> Result<OwnedFd, Errno> {
    openat2(
        CWD,
        base,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )
}

/// Run the open seam and classify its failure. Tests inject the seam to cover
/// kernels or filesystems where `openat2` is unsupported.
pub(super) fn open_with(
    base: &OsStr,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> Result<OwnedFd, MarkerSlotFailure> {
    open(base).map_err(classify_open_error)
}
