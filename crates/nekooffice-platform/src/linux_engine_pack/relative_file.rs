//! Root lexical validation and constrained relative-leaf opens.
//!
//! Every relative leaf open is anchored at the scope's held root descriptor
//! with `RESOLVE_BENEATH | NO_SYMLINKS | NO_MAGICLINKS`. There is no fallback
//! to `openat`/`open`: a kernel without `openat2` must fail closed. The leaf
//! is opened non-blocking so a FIFO or device cannot stall the caller.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;

use nekooffice_engine_pack::ResourcePath;
use rustix::fs::{Mode, OFlags, ResolveFlags, openat2};
use rustix::io::Errno;

use super::Point;
use super::seam;

pub(super) fn root_bytes(root: &OsStr) -> &[u8] {
    root.as_bytes()
}

/// Lexical policy is applied to raw bytes so non-UTF-8 roots are accepted.
/// The root must be absolute, cannot be `/`, cannot end in `/` and has no
/// empty, `.` or `..` segments; NUL is rejected before reaching syscalls.
pub(super) fn valid_root_bytes(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes[0] != b'/' || bytes == b"/" {
        return false;
    }
    if bytes.contains(&0) || bytes.last() == Some(&b'/') {
        return false;
    }
    for segment in bytes[1..].split(|byte| *byte == b'/') {
        if segment.is_empty() || segment == b"." || segment == b".." {
            return false;
        }
    }
    true
}

const RESOLVE: ResolveFlags = ResolveFlags::BENEATH
    .union(ResolveFlags::NO_SYMLINKS)
    .union(ResolveFlags::NO_MAGICLINKS);

pub(super) fn open_leaf(root: &OwnedFd, relative: &ResourcePath) -> Result<OwnedFd, Errno> {
    seam::errno(Point::LeafOpen, || {
        openat2(
            root,
            relative.as_str(),
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::NOFOLLOW,
            Mode::empty(),
            RESOLVE,
        )
    })
}

/// Re-resolve the same relative path after reading. `OFlags::PATH` opens a
/// reference without consuming data flow or blocking; it is still paired
/// with `NOFOLLOW` and the full symlink/beneath resolution policy so any path
/// replacement (including a symlink swap) is observable.
pub(super) fn reresolve_leaf(root: &OwnedFd, relative: &ResourcePath) -> Result<OwnedFd, Errno> {
    seam::errno(Point::ReresolveOpen, || {
        openat2(
            root,
            relative.as_str(),
            OFlags::PATH | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
            RESOLVE,
        )
    })
}
