//! Shared constrained parent-directory open for Linux file adapters.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
use rustix::io::Errno;

/// Open the raw parent directory once. Symlinks and magic links anywhere in
/// the absolute path fail with `ELOOP`; mount crossings stay allowed because
/// a data folder may live on its own mount. There is no fallback open.
pub(crate) fn raw_openat2(parent: &OsStr) -> Result<OwnedFd, Errno> {
    openat2(
        CWD,
        parent,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )
}
