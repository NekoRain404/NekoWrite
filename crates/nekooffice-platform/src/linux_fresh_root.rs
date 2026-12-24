//! Linux OS adapter for the NKO-129 fresh empty root protocol.
//!
//! The base path is opened exactly once with `openat2(AT_FDCWD, base,
//! O_RDONLY | O_DIRECTORY | O_CLOEXEC, RESOLVE_NO_SYMLINKS |
//! RESOLVE_NO_MAGICLINKS)`; mount crossings are allowed so an ordinary data
//! home works. Any failure, including kernels or filesystems without
//! `openat2` support, fails closed without falling back to a plain open. Every
//! later operation is relative to that base directory fd.
//!
//! Creation only ever creates the target directory and its record through the
//! existing create-only [`LinuxFileCommitPort`](crate::LinuxFileCommitPort).
//! After `mkdirat` succeeds, any error, cancellation or unconfirmed commit is
//! reported as `MayHaveChanged`: residue is never deleted or retried here.
//! Observations returned here are raw adapter DTOs, not authority; only the
//! storage/migration validation layer turns a `CreatedConfirmed` observation
//! into a limited receipt and an `Observed` observation into a read-only
//! snapshot.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStringExt;

use nekooffice_storage::fresh_root::{
    CancelFlag, FreshRootCreateOutcome, FreshRootDirectoryObservation, FreshRootEntries,
    FreshRootEntry, FreshRootGuardState, FreshRootObservation, FreshRootObserveOutcome,
    FreshRootPort, FreshRootRecordFile, FreshRootRecordObservation, FreshRootRefusal,
    FreshRootRequest, MAX_ROOT_RECORD_BYTES, MAX_ROOT_RECORD_READ_BYTES, ROOT_RECORD_LEAF,
};
use rustix::fs::{
    AtFlags, CWD, Dir, FileType, Mode, OFlags, ResolveFlags, Stat, fstat, openat2, statat,
};
use rustix::io::Errno;
use rustix::process::geteuid;

pub(crate) mod create;
mod observe;
#[cfg(test)]
mod tests;

/// Stateless Linux provider for the fresh empty root protocol. Every call
/// opens its own base and target fds and keeps no shared transaction state.
pub struct LinuxFreshRootPort;

impl LinuxFreshRootPort {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxFreshRootPort {
    fn default() -> Self {
        Self
    }
}

impl FreshRootPort for LinuxFreshRootPort {
    fn create(&self, request: &FreshRootRequest, cancel: &CancelFlag) -> FreshRootCreateOutcome {
        create::create(request, cancel)
    }

    fn observe(&self, request: &FreshRootRequest) -> FreshRootObserveOutcome {
        observe::observe(request)
    }
}

/// Why opening the absolute base failed; mapped to finite refusal reasons for
/// create and to `Indeterminate` for observe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BaseOpenFailure {
    Missing,
    NotDirectory,
    PermissionDenied,
    Unavailable,
    UnsafeBase,
    Unsupported,
}

impl BaseOpenFailure {
    pub(super) fn refusal(self) -> FreshRootRefusal {
        match self {
            Self::Missing => FreshRootRefusal::BaseMissing,
            Self::NotDirectory => FreshRootRefusal::BaseNotDirectory,
            Self::PermissionDenied => FreshRootRefusal::BasePermissionDenied,
            Self::Unavailable => FreshRootRefusal::BaseUnavailable,
            Self::UnsafeBase => FreshRootRefusal::UnsafeBase,
            Self::Unsupported => FreshRootRefusal::Unsupported,
        }
    }
}

/// `openat2` reports a symlink or magic link in the path as `ELOOP` under
/// `RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS`; an old kernel returns
/// `ENOSYS` and an unknown resolve flag returns `EINVAL`. None of these fall
/// back to an unconstrained ordinary open.
fn classify_base_open(error: Errno) -> BaseOpenFailure {
    match error {
        Errno::NOENT => BaseOpenFailure::Missing,
        Errno::NOTDIR => BaseOpenFailure::NotDirectory,
        Errno::ACCESS | Errno::PERM => BaseOpenFailure::PermissionDenied,
        Errno::LOOP => BaseOpenFailure::UnsafeBase,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => BaseOpenFailure::Unsupported,
        _ => BaseOpenFailure::Unavailable,
    }
}

pub(super) fn open_base(base: &OsStr) -> Result<OwnedFd, BaseOpenFailure> {
    openat2(
        CWD,
        base,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        // Symlinks and magic links are rejected along the whole absolute path.
        // Mount crossings stay allowed: a separate data mount is ordinary.
        ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS,
    )
    .map_err(classify_base_open)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeafPresence {
    Absent,
    Present,
}

/// `lstat` one base-relative leaf without following a symlink. Only `ENOENT`
/// means absent; every other error is returned so callers fail closed.
pub(super) fn leaf_presence(base_fd: &OwnedFd, leaf: &OsStr) -> Result<LeafPresence, Errno> {
    match statat(base_fd, leaf, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => Ok(LeafPresence::Present),
        Err(Errno::NOENT) => Ok(LeafPresence::Absent),
        Err(error) => Err(error),
    }
}

/// Enumerate at most two real entries (`.` and `..` skipped). The DTO never
/// needs more than `One` or `MoreThanOne`; reading stops as soon as a second
/// entry appears.
pub(super) fn enumerate_entries(dir_fd: &OwnedFd) -> Result<FreshRootEntries, ()> {
    let mut dir = Dir::read_from(dir_fd).map_err(|_| ())?;
    let mut found = None;
    loop {
        match dir.read() {
            None => break,
            Some(Err(_)) => return Err(()),
            Some(Ok(entry)) => {
                let name = entry.file_name().to_bytes();
                if name == b"." || name == b".." {
                    continue;
                }
                let raw = OsString::from_vec(name.to_vec());
                let fresh = FreshRootEntry::new(raw).map_err(|_| ())?;
                if found.is_some() {
                    return Ok(FreshRootEntries::MoreThanOne);
                }
                found = Some(fresh);
            }
        }
    }
    Ok(match found {
        Some(entry) => FreshRootEntries::One(entry),
        None => FreshRootEntries::Empty,
    })
}

pub(super) enum DirectoryCheck {
    Valid(FreshRootDirectoryObservation),
    /// The opened object or its path violates the structural gates.
    Conflict,
    /// An OS call failed; callers classify it against their phase.
    Failed,
}

/// Verify the opened target directory's structure and recompute
/// `path_matches_fd` by comparing the base-relative path identity with the
/// opened fd identity. The flag is never hard-coded.
pub(super) fn check_directory(
    root_fd: &OwnedFd,
    base_fd: &OwnedFd,
    target_leaf: &OsStr,
) -> DirectoryCheck {
    let Ok(stat) = fstat(root_fd) else {
        return DirectoryCheck::Failed;
    };
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
        return DirectoryCheck::Conflict;
    }
    let path_matches_fd = path_stat_matches(base_fd, target_leaf, &stat);
    let directory = FreshRootDirectoryObservation::new(
        stat.st_dev,
        stat.st_ino,
        stat.st_uid,
        stat.st_mode,
        true,
        stat.st_uid == geteuid().as_raw(),
        path_matches_fd,
    );
    let owner_ok = directory.owner_matches_euid();
    // Group/other bits must stay clear; mode is captured raw from fstat.
    if !owner_ok || directory.mode() & 0o077 != 0 || !directory.path_matches_fd() {
        return DirectoryCheck::Conflict;
    }
    DirectoryCheck::Valid(directory)
}

fn path_stat_matches(base_fd: &OwnedFd, target_leaf: &OsStr, fd_stat: &Stat) -> bool {
    match statat(base_fd, target_leaf, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(path_stat) => {
            FileType::from_raw_mode(path_stat.st_mode) == FileType::Directory
                && path_stat.st_dev == fd_stat.st_dev
                && path_stat.st_ino == fd_stat.st_ino
        }
        Err(_) => false,
    }
}

pub(super) enum RecordCheck {
    Present(Vec<u8>),
    Absent,
    /// Not a regular file (or a symlink), overlong, changed while read, or
    /// replaced under the same name.
    Conflict,
    /// An OS call failed.
    Failed,
}

/// Read the record file bounded to exactly `MAX_ROOT_RECORD_READ_BYTES`
/// (`4113`), never `+1`. More than `MAX_ROOT_RECORD_BYTES` actual bytes is a
/// conflict; the extra byte exists only to detect an overlong file. The schema
/// itself is never parsed here.
pub(super) fn read_record(root_fd: &OwnedFd) -> RecordCheck {
    let path_stat = match statat(root_fd, ROOT_RECORD_LEAF, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return RecordCheck::Absent,
        Err(Errno::NOTDIR) => return RecordCheck::Conflict,
        Err(_) => return RecordCheck::Failed,
    };
    if FileType::from_raw_mode(path_stat.st_mode) != FileType::RegularFile {
        return RecordCheck::Conflict;
    }
    // O_NONBLOCK|O_NOCTTY keep the open from blocking if the leaf is swapped
    // for a FIFO between lstat and open; O_NOFOLLOW refuses a symlink swap.
    let fd = match rustix::fs::openat(
        root_fd,
        ROOT_RECORD_LEAF,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::LOOP | Errno::NOENT | Errno::ISDIR | Errno::NOTDIR) => {
            return RecordCheck::Conflict;
        }
        Err(_) => return RecordCheck::Failed,
    };
    let opened = match fstat(&fd) {
        Ok(stat) => stat,
        Err(_) => return RecordCheck::Failed,
    };
    if FileType::from_raw_mode(opened.st_mode) != FileType::RegularFile
        || opened.st_dev != path_stat.st_dev
        || opened.st_ino != path_stat.st_ino
    {
        return RecordCheck::Conflict;
    }
    let mut file = File::from(fd);
    let mut buffer = [0u8; MAX_ROOT_RECORD_READ_BYTES];
    let mut filled = 0usize;
    while filled < buffer.len() {
        match file.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return RecordCheck::Failed,
        }
    }
    if filled > MAX_ROOT_RECORD_BYTES {
        return RecordCheck::Conflict;
    }
    let after = match fstat(&file) {
        Ok(stat) => stat,
        Err(_) => return RecordCheck::Failed,
    };
    if FileType::from_raw_mode(after.st_mode) != FileType::RegularFile
        || after.st_dev != opened.st_dev
        || after.st_ino != opened.st_ino
        || after.st_size != filled as i64
    {
        return RecordCheck::Conflict;
    }
    RecordCheck::Present(buffer[..filled].to_vec())
}

pub(super) fn record_observation(bytes: Vec<u8>) -> Option<FreshRootRecordObservation> {
    FreshRootRecordFile::new(true, bytes)
        .ok()
        .map(FreshRootRecordObservation::Present)
}

pub(super) fn assemble_observation(
    entries: FreshRootEntries,
    record: FreshRootRecordObservation,
    guards: [FreshRootGuardState; 2],
    directory: FreshRootDirectoryObservation,
    base_sync_confirmed: bool,
    commit_confirmed: bool,
) -> FreshRootObservation {
    FreshRootObservation::new(
        entries,
        record,
        guards,
        directory,
        base_sync_confirmed,
        commit_confirmed,
    )
}
