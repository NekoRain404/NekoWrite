//! Parent-directory open seam for the read-only existing-file check.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use nekooffice_storage::existing_file::ExistingFileCheckOutcome;
use rustix::io::Errno;

use super::mapping::map_parent_open_error;

pub(super) fn open_parent_with(
    parent: &OsStr,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> Result<OwnedFd, ExistingFileCheckOutcome> {
    open(parent).map_err(map_parent_open_error)
}
