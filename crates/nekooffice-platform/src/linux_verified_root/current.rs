//! Read-only currentness check used only to invalidate a session handle.
//! Every failed open/identity/record/guard check returns `Stale`; this module
//! never re-authorizes, mints a new handle or targets later IO by path.

use rustix::fs::{Mode, OFlags, fstat, openat};

use crate::linux_fresh_root::{
    DirectoryCheck, LeafPresence, check_directory, leaf_presence, open_base,
};

use super::verify::{RecordValidation, validate_record};
use super::{RootCurrentState, RootIdentity, VerifiedRoot};

pub(super) fn check_current(root: &VerifiedRoot) -> RootCurrentState {
    let stored = fstat(&root.root_fd)
        .ok()
        .and_then(|stat| RootIdentity::from_stat(&stat));
    if stored != Some(root.identity) {
        return RootCurrentState::Stale;
    }
    let Ok(base_fd) = open_base(&root.base) else {
        return RootCurrentState::Stale;
    };
    let Some(base_identity) = fstat(&base_fd)
        .ok()
        .and_then(|stat| RootIdentity::from_stat(&stat))
    else {
        return RootCurrentState::Stale;
    };
    if base_identity != root.base_identity {
        return RootCurrentState::Stale;
    }
    if !guards_absent(&base_fd, root) {
        return RootCurrentState::Stale;
    }
    let Ok(root_fd) = openat(
        &base_fd,
        &root.target_leaf,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) else {
        return RootCurrentState::Stale;
    };
    let DirectoryCheck::Valid(directory) = check_directory(&root_fd, &base_fd, &root.target_leaf)
    else {
        return RootCurrentState::Stale;
    };
    if RootIdentity::from_observation(directory) != root.identity {
        return RootCurrentState::Stale;
    }
    if !matches!(
        validate_record(&root_fd, &root.record_bytes),
        RecordValidation::Valid
    ) {
        return RootCurrentState::Stale;
    }
    if !guards_absent(&base_fd, root) {
        return RootCurrentState::Stale;
    }
    let DirectoryCheck::Valid(final_directory) =
        check_directory(&root_fd, &base_fd, &root.target_leaf)
    else {
        return RootCurrentState::Stale;
    };
    if RootIdentity::from_observation(final_directory) != root.identity {
        return RootCurrentState::Stale;
    }
    RootCurrentState::Current
}

fn guards_absent(base_fd: &std::os::fd::OwnedFd, root: &VerifiedRoot) -> bool {
    root.guard_leaves
        .iter()
        .all(|guard| matches!(leaf_presence(base_fd, guard), Ok(LeafPresence::Absent)))
}
