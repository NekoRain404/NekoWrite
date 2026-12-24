//! One-shot constrained parent open and frozen errno classification.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use nekooffice_storage::selected_file::SelectedFileWriteOutcome;
use rustix::io::Errno;

pub(super) use crate::linux_file_open::raw_openat2;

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

/// Run the open seam and classify its failure. Tests inject this seam to
/// cover kernels or filesystems where `openat2` is unsupported.
pub(super) fn open_parent_with(
    parent: &OsStr,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> Result<OwnedFd, SelectedFileWriteOutcome> {
    open(parent).map_err(classify_parent_open_error)
}
