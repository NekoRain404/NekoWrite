//! Bounded read-only inspection of the fixed marker leaf.
//!
//! The leaf is checked with `statat(..., SYMLINK_NOFOLLOW)` relative to the
//! opened base fd. Only a regular file is opened, with `O_NOFOLLOW|
//! O_NONBLOCK|O_NOCTTY` so a symlink or FIFO swap cannot follow or block.
//! The opened fd identity is re-verified against the path and the read is
//! bounded to `MIGRATION_MARKER_MAX_FILE_BYTES + 1`, detecting an overlong
//! file without ever copying more than that many bytes.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::OwnedFd;

use nekooffice_storage::migration_marker::{
    MIGRATION_MARKER_LEAF, MIGRATION_MARKER_MAX_FILE_BYTES, MarkerFileBytes, MarkerInspectOutcome,
    MarkerSlotFailure, MarkerSlotRequest,
};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat, fstat, openat, statat};
use rustix::io::Errno;

use super::open::{classify_open_error, raw_openat2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InspectPoint {
    Stat,
    Opened,
    Verified,
    Read,
}

pub(super) fn inspect(
    request: &MarkerSlotRequest,
) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
    inspect_with(request, raw_openat2, |_| {})
}

pub(super) fn inspect_with(
    request: &MarkerSlotRequest,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
    mut hook: impl FnMut(InspectPoint),
) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
    let base_fd = open(request.base()).map_err(classify_open_error)?;
    let path_stat = match statat(&base_fd, MIGRATION_MARKER_LEAF, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return Ok(MarkerInspectOutcome::Absent),
        Err(error) => return Err(classify_stat_error(error)),
    };
    match FileType::from_raw_mode(path_stat.st_mode) {
        FileType::Symlink => return Err(MarkerSlotFailure::UnsafePath),
        FileType::RegularFile => {}
        _ => return Err(MarkerSlotFailure::NotRegular),
    }
    check_declared_size(&path_stat)?;
    hook(InspectPoint::Stat);
    let fd = match openat(
        &base_fd,
        MIGRATION_MARKER_LEAF,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(error) => return Err(classify_open_leaf_error(error)),
    };
    hook(InspectPoint::Opened);
    let opened = fstat(&fd).map_err(|_| MarkerSlotFailure::Unavailable)?;
    if FileType::from_raw_mode(opened.st_mode) != FileType::RegularFile
        || opened.st_dev != path_stat.st_dev
        || opened.st_ino != path_stat.st_ino
    {
        return Err(MarkerSlotFailure::Unavailable);
    }
    check_declared_size(&opened)?;
    let expected_len =
        usize::try_from(opened.st_size).map_err(|_| MarkerSlotFailure::Unavailable)?;
    verify_path_identity(&base_fd, &opened)?;
    hook(InspectPoint::Verified);
    let mut file = File::from(fd);
    let bytes = read_bounded_from(|buffer| file.read(buffer))?;
    hook(InspectPoint::Read);
    let after = fstat(&file).map_err(|_| MarkerSlotFailure::Unavailable)?;
    if FileType::from_raw_mode(after.st_mode) != FileType::RegularFile
        || after.st_dev != opened.st_dev
        || after.st_ino != opened.st_ino
    {
        return Err(MarkerSlotFailure::Unavailable);
    }
    check_declared_size(&after)?;
    // A file that grew, shrank or changed size between the identity check and
    // the read is not a stable snapshot: fail closed instead of returning a
    // torn prefix or treating a truncation as an empty marker.
    if after.st_size != opened.st_size || bytes.len() != expected_len {
        return Err(MarkerSlotFailure::Unavailable);
    }
    verify_path_identity(&base_fd, &opened)?;
    let marker_bytes = MarkerFileBytes::new(bytes).map_err(|_| MarkerSlotFailure::Oversized)?;
    Ok(MarkerInspectOutcome::Present(marker_bytes))
}

fn classify_stat_error(error: Errno) -> MarkerSlotFailure {
    match error {
        Errno::ACCESS | Errno::PERM => MarkerSlotFailure::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => MarkerSlotFailure::Unsupported,
        _ => MarkerSlotFailure::Unavailable,
    }
}

fn classify_open_leaf_error(error: Errno) -> MarkerSlotFailure {
    match error {
        Errno::LOOP => MarkerSlotFailure::UnsafePath,
        Errno::ACCESS | Errno::PERM => MarkerSlotFailure::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => MarkerSlotFailure::Unsupported,
        _ => MarkerSlotFailure::Unavailable,
    }
}

/// A negative size cannot be a valid file size; anything above the shared
/// storage bound is overlong even before any byte is read.
fn check_declared_size(stat: &Stat) -> Result<(), MarkerSlotFailure> {
    let size = u64::try_from(stat.st_size).map_err(|_| MarkerSlotFailure::Oversized)?;
    if size > MIGRATION_MARKER_MAX_FILE_BYTES as u64 {
        return Err(MarkerSlotFailure::Oversized);
    }
    Ok(())
}

/// Re-stat the leaf relative to the base fd to prove the opened inode is still
/// the one reachable at that name (a rename or replacement detected here is a
/// finite failure, never an absence).
fn verify_path_identity(base_fd: &OwnedFd, opened: &Stat) -> Result<(), MarkerSlotFailure> {
    let current = statat(base_fd, MIGRATION_MARKER_LEAF, AtFlags::SYMLINK_NOFOLLOW)
        .map_err(|_| MarkerSlotFailure::Unavailable)?;
    if FileType::from_raw_mode(current.st_mode) != FileType::RegularFile
        || current.st_dev != opened.st_dev
        || current.st_ino != opened.st_ino
    {
        return Err(MarkerSlotFailure::Unavailable);
    }
    Ok(())
}

/// Read at most `MAX + 1` bytes so an overlong file is distinguished from an
/// exact-`MAX` file without ever buffering more. Interrupted reads retry;
/// any other read error fails closed.
pub(super) fn read_bounded_from(
    mut read: impl FnMut(&mut [u8]) -> io::Result<usize>,
) -> Result<Vec<u8>, MarkerSlotFailure> {
    let limit = MIGRATION_MARKER_MAX_FILE_BYTES
        .checked_add(1)
        .ok_or(MarkerSlotFailure::Unavailable)?;
    let mut buffer = vec![0u8; limit];
    let mut filled = 0usize;
    while filled < limit {
        match read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(count) => {
                let next = filled
                    .checked_add(count)
                    .filter(|total| *total <= limit)
                    .ok_or(MarkerSlotFailure::Unavailable)?;
                filled = next;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(MarkerSlotFailure::Unavailable),
        }
    }
    if filled > MIGRATION_MARKER_MAX_FILE_BYTES {
        return Err(MarkerSlotFailure::Oversized);
    }
    buffer.truncate(filled);
    Ok(buffer)
}
