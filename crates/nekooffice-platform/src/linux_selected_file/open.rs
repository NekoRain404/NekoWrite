//! One-shot constrained parent open and frozen errno classification.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use nekooffice_storage::selected_file::SelectedFileWriteOutcome;
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
use rustix::io::Errno;

/// Frozen parent-open errno mapping. Everything not named here is
/// `Unavailable`, including resource exhaustion and IO errors.
pub(super) fn classify_parent_open_error(error: Errno) -> SelectedFileWriteOutcome {
    match error {
        Errno::NOENT => SelectedFileWriteOutcome::ParentMissing,
        Errno::NOTDIR => SelectedFileWriteOutcome::ParentNotDirectory,
        Errno::LOOP => SelectedFileWriteOutcome::UnsafePath,
        Errno::ACCESS | Errno::PERM => SelectedFileWriteOutcome::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => SelectedFileWriteOutcome::Unsupported,
        _ => SelectedFileWriteOutcome::Unavailable,
    }
}

/// Open the raw parent directory once. Symlinks and magic links anywhere in
/// the absolute path fail with `ELOOP`; mount crossings stay allowed because
/// a data folder may live on its own mount. There is no fallback open.
pub(super) fn raw_openat2(parent: &OsStr) -> Result<OwnedFd, Errno> {
    openat2(
        CWD,
        parent,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )
}

/// Run the open seam and classify its failure. Tests inject this seam to
/// cover kernels or filesystems where `openat2` is unsupported.
pub(super) fn open_parent_with(
    parent: &OsStr,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> Result<OwnedFd, SelectedFileWriteOutcome> {
    open(parent).map_err(classify_parent_open_error)
}
