//! Read-only observation of an existing fresh empty root. No fsync, creation,
//! commit or upgrade: an `Observed` outcome always carries
//! `base_sync_confirmed = false` and `commit_confirmed = false`.

use std::os::unix::ffi::OsStrExt;

use nekooffice_storage::fresh_root::{
    FreshRootEntries, FreshRootGuardState, FreshRootObservation, FreshRootObserveOutcome,
    FreshRootRequest, ROOT_RECORD_LEAF,
};
use rustix::fs::{Mode, OFlags, openat};

use super::{
    DirectoryCheck, LeafPresence, RecordCheck, assemble_observation, check_directory,
    enumerate_entries, leaf_presence, open_base, read_record, record_observation,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ObservePoint {
    AfterOpenTarget,
    BeforeFinalVerify,
}

pub(super) fn observe(request: &FreshRootRequest) -> FreshRootObserveOutcome {
    observe_impl(request, |_| {})
}

#[cfg(test)]
// Test-only observation hook; production `observe` passes a no-op.
pub(super) fn observe_with_hook(
    request: &FreshRootRequest,
    hook: impl FnMut(ObservePoint),
) -> FreshRootObserveOutcome {
    observe_impl(request, hook)
}

fn observe_impl(
    request: &FreshRootRequest,
    mut hook: impl FnMut(ObservePoint),
) -> FreshRootObserveOutcome {
    let Ok(base_fd) = open_base(request.base()) else {
        return FreshRootObserveOutcome::Indeterminate;
    };
    for guard in request.guard_leaves() {
        if !matches!(leaf_presence(&base_fd, guard), Ok(LeafPresence::Absent)) {
            return FreshRootObserveOutcome::Indeterminate;
        }
    }
    let Ok(root_fd) = openat(
        &base_fd,
        request.target_leaf(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) else {
        return FreshRootObserveOutcome::Indeterminate;
    };
    hook(ObservePoint::AfterOpenTarget);
    let DirectoryCheck::Valid(_) = check_directory(&root_fd, &base_fd, request.target_leaf())
    else {
        return FreshRootObserveOutcome::Indeterminate;
    };
    let Ok(entries) = enumerate_entries(&root_fd) else {
        return FreshRootObserveOutcome::Indeterminate;
    };
    if !record_only(&entries) {
        return FreshRootObserveOutcome::Indeterminate;
    }
    let RecordCheck::Present(record_bytes) = read_record(&root_fd) else {
        return FreshRootObserveOutcome::Indeterminate;
    };
    // The platform does not parse the record schema; raw equality with the
    // request's expected bytes is the only corruption/mismatch check here.
    if record_bytes.as_slice() != request.record_bytes() {
        return FreshRootObserveOutcome::Indeterminate;
    }
    for guard in request.guard_leaves() {
        if !matches!(leaf_presence(&base_fd, guard), Ok(LeafPresence::Absent)) {
            return FreshRootObserveOutcome::Indeterminate;
        }
    }
    let Ok(entries) = enumerate_entries(&root_fd) else {
        return FreshRootObserveOutcome::Indeterminate;
    };
    if !record_only(&entries) {
        return FreshRootObserveOutcome::Indeterminate;
    }
    hook(ObservePoint::BeforeFinalVerify);
    let DirectoryCheck::Valid(directory) =
        check_directory(&root_fd, &base_fd, request.target_leaf())
    else {
        return FreshRootObserveOutcome::Indeterminate;
    };
    let Some(record) = record_observation(record_bytes) else {
        return FreshRootObserveOutcome::Indeterminate;
    };
    let observation: FreshRootObservation = assemble_observation(
        entries,
        record,
        [FreshRootGuardState::Absent; 2],
        directory,
        false,
        false,
    );
    FreshRootObserveOutcome::Observed(observation)
}

fn record_only(entries: &FreshRootEntries) -> bool {
    matches!(
        entries,
        FreshRootEntries::One(entry)
            if entry.as_os_str().as_bytes() == ROOT_RECORD_LEAF.as_bytes()
    )
}
