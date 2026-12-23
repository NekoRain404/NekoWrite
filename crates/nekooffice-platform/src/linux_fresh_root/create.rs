//! Narrow create transaction for one fresh empty root under a base directory.

use std::os::unix::ffi::OsStrExt;

use nekooffice_storage::fresh_root::{
    CancelFlag, FreshRootCreateOutcome, FreshRootEntries, FreshRootGuardState, FreshRootRefusal,
    FreshRootRequest, ROOT_RECORD_LEAF,
};
use nekooffice_storage::{
    AttemptId, Baseline, Candidate, CommitAttempt, CommitOutcome, CommitRequest,
};
use rustix::fs::{Mode, OFlags, fsync, mkdirat, openat};
use rustix::io::{Errno, dup};

use super::{
    DirectoryCheck, LeafPresence, RecordCheck, assemble_observation, check_directory,
    enumerate_entries, leaf_presence, open_base, read_record, record_observation,
};
use crate::linux_file_commit::LinuxFileCommitPort;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CreatePoint {
    BeforeMkdir,
    AfterMkdir,
    AfterOpenTarget,
    AfterBaseSync,
    AfterCommit,
    BeforeFinalVerify,
}

pub(super) fn create(request: &FreshRootRequest, cancel: &CancelFlag) -> FreshRootCreateOutcome {
    create_impl(request, cancel, |_| {})
}

#[cfg(test)]
// Test-only observation hook; production `create` always passes a no-op so
// tests can exercise cancellation, permission changes and path replacement
// at deterministic command boundaries without adding a public seam.
pub(super) fn create_with_hook(
    request: &FreshRootRequest,
    cancel: &CancelFlag,
    hook: impl FnMut(CreatePoint),
) -> FreshRootCreateOutcome {
    create_impl(request, cancel, hook)
}

fn create_impl(
    request: &FreshRootRequest,
    cancel: &CancelFlag,
    mut hook: impl FnMut(CreatePoint),
) -> FreshRootCreateOutcome {
    if cancel.is_cancelled() {
        return FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::Cancelled);
    }
    // One constrained open of the absolute base; no fallback open on failure.
    let base_fd = match open_base(request.base()) {
        Ok(fd) => fd,
        Err(failure) => {
            return FreshRootCreateOutcome::RefusedNoChange(failure.refusal());
        }
    };
    if cancel.is_cancelled() {
        return FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::Cancelled);
    }
    // Three-leaf gate relative to the base fd: target, then both guards.
    match leaf_presence(&base_fd, request.target_leaf()) {
        Ok(LeafPresence::Absent) => {}
        Ok(LeafPresence::Present) => return FreshRootCreateOutcome::AlreadyPresent,
        Err(error) => {
            return FreshRootCreateOutcome::RefusedNoChange(leaf_refusal(error));
        }
    }
    for guard in request.guard_leaves() {
        match leaf_presence(&base_fd, guard) {
            Ok(LeafPresence::Absent) => {}
            Ok(LeafPresence::Present) => {
                return FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::GuardPresent);
            }
            Err(error) => {
                return FreshRootCreateOutcome::RefusedNoChange(leaf_refusal(error));
            }
        }
    }
    // Last cancellation point with a provable no-change result.
    if cancel.is_cancelled() {
        return FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::Cancelled);
    }
    hook(CreatePoint::BeforeMkdir);
    match mkdirat(
        &base_fd,
        request.target_leaf(),
        Mode::RUSR | Mode::WUSR | Mode::XUSR,
    ) {
        Ok(()) => {}
        Err(Errno::EXIST) => return FreshRootCreateOutcome::AlreadyPresent,
        Err(error) => return mkdir_failure(error),
    }
    hook(CreatePoint::AfterMkdir);

    // From here the target directory exists on disk; every failure, conflict
    // or cancellation is reported without claiming no change or success.
    if cancel.is_cancelled() {
        return FreshRootCreateOutcome::MayHaveChanged;
    }
    let root_fd = match openat(
        &base_fd,
        request.target_leaf(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(_) => return FreshRootCreateOutcome::MayHaveChanged,
    };
    hook(CreatePoint::AfterOpenTarget);
    if cancel.is_cancelled() {
        return FreshRootCreateOutcome::MayHaveChanged;
    }
    let initial_directory = match check_directory(&root_fd, &base_fd, request.target_leaf()) {
        DirectoryCheck::Valid(directory) => directory,
        DirectoryCheck::Conflict => return FreshRootCreateOutcome::Indeterminate,
        DirectoryCheck::Failed => return FreshRootCreateOutcome::MayHaveChanged,
    };
    match enumerate_entries(&root_fd) {
        Ok(FreshRootEntries::Empty) => {}
        Ok(_) => return FreshRootCreateOutcome::Indeterminate,
        Err(()) => return FreshRootCreateOutcome::MayHaveChanged,
    }
    if cancel.is_cancelled() {
        return FreshRootCreateOutcome::MayHaveChanged;
    }
    if fsync(&base_fd).is_err() {
        return FreshRootCreateOutcome::MayHaveChanged;
    }
    // Reaching the final assembly below is the only path that reports
    // base_sync_confirmed; fsync failure above already returned.
    hook(CreatePoint::AfterBaseSync);
    if cancel.is_cancelled() {
        return FreshRootCreateOutcome::MayHaveChanged;
    }
    let commit_dir = match dup(&root_fd) {
        Ok(fd) => fd,
        Err(_) => return FreshRootCreateOutcome::MayHaveChanged,
    };
    let mut port = match LinuxFileCommitPort::from_directory(commit_dir, ROOT_RECORD_LEAF) {
        Ok(port) => port,
        Err(_) => return FreshRootCreateOutcome::MayHaveChanged,
    };
    let commit_request = CommitRequest {
        attempt: AttemptId(format!(
            "linux-fresh-root:{}-{}",
            initial_directory.dev(),
            initial_directory.ino()
        )),
        baseline: Baseline::Absent,
        lease: None,
        candidate: Candidate(request.record_bytes().to_vec()),
    };
    let attempt = CommitAttempt::execute(commit_request, &mut port, || cancel.is_cancelled());
    if !matches!(attempt.outcome(), Some(CommitOutcome::Committed(_))) {
        // Reconcile/Unknown, NotPublished (after mkdir) and in-flight/absent
        // outcomes all leave possible residue and never claim success.
        return FreshRootCreateOutcome::MayHaveChanged;
    }
    hook(CreatePoint::AfterCommit);
    if cancel.is_cancelled() {
        return FreshRootCreateOutcome::MayHaveChanged;
    }
    let record_bytes = match read_record(&root_fd) {
        RecordCheck::Present(bytes) => bytes,
        RecordCheck::Absent | RecordCheck::Conflict => {
            return FreshRootCreateOutcome::Indeterminate;
        }
        RecordCheck::Failed => return FreshRootCreateOutcome::MayHaveChanged,
    };
    if record_bytes.as_slice() != request.record_bytes() {
        return FreshRootCreateOutcome::Indeterminate;
    }
    let entries = match enumerate_entries(&root_fd) {
        Ok(entries) => entries,
        Err(()) => return FreshRootCreateOutcome::MayHaveChanged,
    };
    let record_only = matches!(
        &entries,
        FreshRootEntries::One(entry)
            if entry.as_os_str().as_bytes() == ROOT_RECORD_LEAF.as_bytes()
    );
    if !record_only {
        return FreshRootCreateOutcome::Indeterminate;
    }
    for guard in request.guard_leaves() {
        match leaf_presence(&base_fd, guard) {
            Ok(LeafPresence::Absent) => {}
            Ok(LeafPresence::Present) => return FreshRootCreateOutcome::Indeterminate,
            Err(_) => return FreshRootCreateOutcome::MayHaveChanged,
        }
    }
    hook(CreatePoint::BeforeFinalVerify);
    let directory = match check_directory(&root_fd, &base_fd, request.target_leaf()) {
        DirectoryCheck::Valid(directory) => directory,
        DirectoryCheck::Conflict => return FreshRootCreateOutcome::Indeterminate,
        DirectoryCheck::Failed => return FreshRootCreateOutcome::MayHaveChanged,
    };
    if cancel.is_cancelled() {
        return FreshRootCreateOutcome::MayHaveChanged;
    }
    let Some(record) = record_observation(record_bytes) else {
        return FreshRootCreateOutcome::Indeterminate;
    };
    let observation = assemble_observation(
        entries,
        record,
        [FreshRootGuardState::Absent; 2],
        directory,
        true,
        true,
    );
    FreshRootCreateOutcome::CreatedConfirmed(observation)
}

/// Pre-mkdir leaf inspection errors prove no directory was created.
fn leaf_refusal(error: Errno) -> FreshRootRefusal {
    match error {
        Errno::ACCESS | Errno::PERM => FreshRootRefusal::BasePermissionDenied,
        _ => FreshRootRefusal::BaseUnavailable,
    }
}

/// A failed `mkdirat` normally guarantees no directory was created; only the
/// provably no-change errno classes are reported as `RefusedNoChange`, while
/// an unexpected ambiguous failure fails closed as `MayHaveChanged`.
fn mkdir_failure(error: Errno) -> FreshRootCreateOutcome {
    match error {
        Errno::ACCESS | Errno::PERM => {
            FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::BasePermissionDenied)
        }
        Errno::ROFS
        | Errno::NOSPC
        | Errno::DQUOT
        | Errno::NAMETOOLONG
        | Errno::NOENT
        | Errno::NOTDIR => {
            FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::BaseUnavailable)
        }
        _ => FreshRootCreateOutcome::MayHaveChanged,
    }
}
