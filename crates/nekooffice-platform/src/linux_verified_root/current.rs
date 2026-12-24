//! Shared root currentness check used by session recheck and settings ports.
//! Every failed open/identity/record/guard check returns `Stale`; this module
//! never re-authorizes, mints a new handle or targets later IO by path.

use std::ffi::{OsStr, OsString};
use std::os::fd::OwnedFd;

use rustix::fs::{Mode, OFlags, fstat, openat};

use crate::linux_fresh_root::{
    DirectoryCheck, LeafPresence, check_directory, leaf_presence, open_base,
};

use super::RootCurrentState;
use super::RootIdentity;
use super::VerifiedRoot;
use super::verify::{RecordValidation, validate_record};

pub(super) fn check_current(root: &VerifiedRoot) -> RootCurrentState {
    check_parts(
        &root.root_fd,
        root.identity,
        root.base_identity,
        &root.base,
        &root.target_leaf,
        &root.guard_leaves,
        &root.record_bytes,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn check_parts(
    root_fd: &OwnedFd,
    identity: RootIdentity,
    base_identity: RootIdentity,
    base: &OsStr,
    target_leaf: &OsStr,
    guard_leaves: &[OsString; 2],
    record_bytes: &[u8],
) -> RootCurrentState {
    let stored = fstat(root_fd)
        .ok()
        .and_then(|stat| RootIdentity::from_stat(&stat));
    if stored != Some(identity) {
        return RootCurrentState::Stale;
    }
    let Ok(base_fd) = open_base(base) else {
        return RootCurrentState::Stale;
    };
    let Some(path_base_identity) = fstat(&base_fd)
        .ok()
        .and_then(|stat| RootIdentity::from_stat(&stat))
    else {
        return RootCurrentState::Stale;
    };
    if path_base_identity != base_identity {
        return RootCurrentState::Stale;
    }
    if !guards_absent(&base_fd, guard_leaves) {
        return RootCurrentState::Stale;
    }
    let Ok(path_root_fd) = openat(
        &base_fd,
        target_leaf,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) else {
        return RootCurrentState::Stale;
    };
    let DirectoryCheck::Valid(directory) = check_directory(&path_root_fd, &base_fd, target_leaf)
    else {
        return RootCurrentState::Stale;
    };
    if RootIdentity::from_observation(directory) != identity {
        return RootCurrentState::Stale;
    }
    if !matches!(
        validate_record(&path_root_fd, record_bytes),
        RecordValidation::Valid
    ) {
        return RootCurrentState::Stale;
    }
    if !guards_absent(&base_fd, guard_leaves) {
        return RootCurrentState::Stale;
    }
    let DirectoryCheck::Valid(final_directory) =
        check_directory(&path_root_fd, &base_fd, target_leaf)
    else {
        return RootCurrentState::Stale;
    };
    if RootIdentity::from_observation(final_directory) != identity {
        return RootCurrentState::Stale;
    }
    RootCurrentState::Current
}

fn guards_absent(base_fd: &OwnedFd, guard_leaves: &[OsString; 2]) -> bool {
    guard_leaves
        .iter()
        .all(|guard| matches!(leaf_presence(base_fd, guard), Ok(LeafPresence::Absent)))
}
