//! Root open for the TeX project snapshot adapter: one constrained openat2,
//! no fallback.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use rustix::io::Errno;

use crate::linux_file_open::raw_openat2;

pub(super) fn open_project_root(root: &OsStr) -> Result<OwnedFd, Errno> {
    raw_openat2(root)
}
