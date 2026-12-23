//! One-shot constrained root open and the frozen errno classification.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use nekooffice_storage::root_inventory::RootInventoryFailure;
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
use rustix::io::Errno;

/// Frozen errno mapping (design revision v2 G7). Everything not named here is
/// `Unavailable`, including resource exhaustion and IO errors.
pub(super) fn classify_open_error(error: Errno) -> RootInventoryFailure {
    match error {
        Errno::NOENT => RootInventoryFailure::RootMissing,
        Errno::NOTDIR => RootInventoryFailure::RootNotDirectory,
        Errno::LOOP => RootInventoryFailure::UnsafePath,
        Errno::ACCESS | Errno::PERM => RootInventoryFailure::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => RootInventoryFailure::Unsupported,
        _ => RootInventoryFailure::Unavailable,
    }
}

/// Run the constrained open seam and classify its failure. There is no
/// fallback path: an unsupported `openat2` or unknown resolve flag refuses the
/// preview instead of opening the path unconstrained.
pub(super) fn open_root_with(
    base: &OsStr,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> Result<OwnedFd, RootInventoryFailure> {
    open(base).map_err(classify_open_error)
}

pub(super) fn open_root(base: &OsStr) -> Result<OwnedFd, RootInventoryFailure> {
    open_root_with(base, |path| {
        openat2(
            CWD,
            path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
            // Symlinks and magic links anywhere in the absolute path fail with
            // `ELOOP`; mount crossings remain allowed because an ordinary data
            // home may live on its own mount.
            ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
        )
    })
}
