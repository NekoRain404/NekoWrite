//! Narrow create transaction for one fresh empty root under a base directory.

use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};

use nekooffice_storage::fresh_root::{
    CancelFlag, FreshRootCreateOutcome, FreshRootEntries, FreshRootGuardState,
    FreshRootObservation, FreshRootRefusal, FreshRootRequest, ROOT_RECORD_LEAF,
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
pub(crate) enum CreatePoint {
    BeforeMkdir,
    AfterMkdir,
    AfterOpenTarget,
    AfterBaseSync,
    AfterCommit,
    BeforeFinalVerify,
}

/// Internal transaction result for the verified-root adapter: the same
/// create-only transaction keeps the final opened directory fd and base fd
/// instead of reopening either path.
#[derive(Debug)]
pub(crate) struct CreatedWithFd {
    pub(crate) observation: FreshRootObservation,
    pub(crate) root_fd: OwnedFd,
    pub(crate) base_fd: OwnedFd,
}

#[derive(Debug)]
pub(crate) enum CreateWithFdOutcome {
    Created(CreatedWithFd),
    RefusedNoChange(FreshRootRefusal),
    AlreadyPresent,
    MayHaveChanged,
    Indeterminate,
}

pub(crate) fn create(request: &FreshRootRequest, cancel: &CancelFlag) -> FreshRootCreateOutcome {
    map_for_existing_port(create_with_fd_impl(request, cancel, |_| {}, false, false))
}

/// Shared transaction helper used by the new verified-root adapter. It is the
/// only create/mkdir implementation; the old port maps/drops the fds above.
pub(crate) fn create_with_fd(
    request: &FreshRootRequest,
    cancel: &CancelFlag,
) -> CreateWithFdOutcome {
    create_with_fd_impl(request, cancel, |_| {}, true, false)
}

#[cfg(test)]
// Test-only observation hook; production `create` always passes a no-op so
// tests can exercise cancellation, permission changes and path replacement
// at deterministic command boundaries without adding a public seam.
pub(crate) fn create_with_hook(
    request: &FreshRootRequest,
    cancel: &CancelFlag,
    hook: impl FnMut(CreatePoint),
) -> FreshRootCreateOutcome {
    map_for_existing_port(create_with_fd_impl(request, cancel, hook, false, false))
}

#[cfg(test)]
pub(crate) fn create_with_fd_with_hook(
    request: &FreshRootRequest,
    cancel: &CancelFlag,
    hook: impl FnMut(CreatePoint),
) -> CreateWithFdOutcome {
    create_with_fd_impl(request, cancel, hook, true, false)
}

#[cfg(test)]
pub(crate) fn create_with_fd_with_unconfirmed_commit(
    request: &FreshRootRequest,
    cancel: &CancelFlag,
    hook: impl FnMut(CreatePoint),
) -> CreateWithFdOutcome {
    // Covers both Unknown and Reconcile post-commit outcomes: they share the
    // same fail-closed non-Committed branch in the verified-root adapter.
    create_with_fd_impl(request, cancel, hook, true, true)
}

fn map_for_existing_port(outcome: CreateWithFdOutcome) -> FreshRootCreateOutcome {
    match outcome {
        CreateWithFdOutcome::Created(created) => {
            FreshRootCreateOutcome::CreatedConfirmed(created.observation)
        }
        CreateWithFdOutcome::RefusedNoChange(reason) => {
            FreshRootCreateOutcome::RefusedNoChange(reason)
        }
        CreateWithFdOutcome::AlreadyPresent => FreshRootCreateOutcome::AlreadyPresent,
        CreateWithFdOutcome::MayHaveChanged => FreshRootCreateOutcome::MayHaveChanged,
        CreateWithFdOutcome::Indeterminate => FreshRootCreateOutcome::Indeterminate,
    }
}

fn create_with_fd_impl(
    request: &FreshRootRequest,
    cancel: &CancelFlag,
    mut hook: impl FnMut(CreatePoint),
    catch_post_mkdir_panic: bool,
    force_unconfirmed_commit: bool,
) -> CreateWithFdOutcome {
    if cancel.is_cancelled() {
        return CreateWithFdOutcome::RefusedNoChange(FreshRootRefusal::Cancelled);
    }
    // One constrained open of the absolute base; no fallback open on failure.
    let base_fd = match open_base(request.base()) {
        Ok(fd) => fd,
        Err(failure) => {
            return CreateWithFdOutcome::RefusedNoChange(failure.refusal());
        }
    };
    if cancel.is_cancelled() {
        return CreateWithFdOutcome::RefusedNoChange(FreshRootRefusal::Cancelled);
    }
    // Three-leaf gate relative to the base fd: target, then both guards.
    match leaf_presence(&base_fd, request.target_leaf()) {
        Ok(LeafPresence::Absent) => {}
        Ok(LeafPresence::Present) => return CreateWithFdOutcome::AlreadyPresent,
        Err(error) => {
            return CreateWithFdOutcome::RefusedNoChange(leaf_refusal(error));
        }
    }
    for guard in request.guard_leaves() {
        match leaf_presence(&base_fd, guard) {
            Ok(LeafPresence::Absent) => {}
            Ok(LeafPresence::Present) => {
                return CreateWithFdOutcome::RefusedNoChange(FreshRootRefusal::GuardPresent);
            }
            Err(error) => {
                return CreateWithFdOutcome::RefusedNoChange(leaf_refusal(error));
            }
        }
    }
    // Last cancellation point with a provable no-change result.
    if cancel.is_cancelled() {
        return CreateWithFdOutcome::RefusedNoChange(FreshRootRefusal::Cancelled);
    }
    hook(CreatePoint::BeforeMkdir);
    match mkdirat(
        &base_fd,
        request.target_leaf(),
        Mode::RUSR | Mode::WUSR | Mode::XUSR,
    ) {
        Ok(()) => {}
        Err(Errno::EXIST) => return CreateWithFdOutcome::AlreadyPresent,
        Err(error) => return mkdir_failure(error),
    }

    // From here the target directory exists on disk; every failure, conflict
    // or cancellation is reported without claiming no change or success. The
    // old fresh-root port keeps its original unwind behavior; the verified-root
    // adapter converts post-mkdir panics into MayHaveChanged fail-closed.
    if catch_post_mkdir_panic {
        match catch_unwind(AssertUnwindSafe(|| {
            create_after_mkdir(
                request,
                cancel,
                base_fd,
                &mut hook,
                force_unconfirmed_commit,
            )
        })) {
            Ok(outcome) => outcome,
            Err(_) => CreateWithFdOutcome::MayHaveChanged,
        }
    } else {
        create_after_mkdir(
            request,
            cancel,
            base_fd,
            &mut hook,
            force_unconfirmed_commit,
        )
    }
}

fn create_after_mkdir(
    request: &FreshRootRequest,
    cancel: &CancelFlag,
    base_fd: OwnedFd,
    hook: &mut impl FnMut(CreatePoint),
    force_unconfirmed_commit: bool,
) -> CreateWithFdOutcome {
    hook(CreatePoint::AfterMkdir);
    if cancel.is_cancelled() {
        return CreateWithFdOutcome::MayHaveChanged;
    }
    let root_fd = match openat(
        &base_fd,
        request.target_leaf(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(_) => return CreateWithFdOutcome::MayHaveChanged,
    };
    hook(CreatePoint::AfterOpenTarget);
    if cancel.is_cancelled() {
        return CreateWithFdOutcome::MayHaveChanged;
    }
    let initial_directory = match check_directory(&root_fd, &base_fd, request.target_leaf()) {
        DirectoryCheck::Valid(directory) => directory,
        DirectoryCheck::Conflict => return CreateWithFdOutcome::Indeterminate,
        DirectoryCheck::Failed => return CreateWithFdOutcome::MayHaveChanged,
    };
    match enumerate_entries(&root_fd) {
        Ok(FreshRootEntries::Empty) => {}
        Ok(_) => return CreateWithFdOutcome::Indeterminate,
        Err(()) => return CreateWithFdOutcome::MayHaveChanged,
    }
    if cancel.is_cancelled() {
        return CreateWithFdOutcome::MayHaveChanged;
    }
    if fsync(&base_fd).is_err() {
        return CreateWithFdOutcome::MayHaveChanged;
    }
    // Reaching the final assembly below is the only path that reports
    // base_sync_confirmed; fsync failure above already returned.
    hook(CreatePoint::AfterBaseSync);
    if cancel.is_cancelled() {
        return CreateWithFdOutcome::MayHaveChanged;
    }
    let commit_dir = match dup(&root_fd) {
        Ok(fd) => fd,
        Err(_) => return CreateWithFdOutcome::MayHaveChanged,
    };
    let mut port = match LinuxFileCommitPort::from_directory(commit_dir, ROOT_RECORD_LEAF) {
        Ok(port) => port,
        Err(_) => return CreateWithFdOutcome::MayHaveChanged,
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
    if force_unconfirmed_commit || !matches!(attempt.outcome(), Some(CommitOutcome::Committed(_))) {
        // Reconcile/Unknown, NotPublished (after mkdir) and in-flight/absent
        // outcomes all leave possible residue and never claim success.
        return CreateWithFdOutcome::MayHaveChanged;
    }
    hook(CreatePoint::AfterCommit);
    if cancel.is_cancelled() {
        return CreateWithFdOutcome::MayHaveChanged;
    }
    let record_bytes = match read_record(&root_fd) {
        RecordCheck::Present(bytes) => bytes,
        RecordCheck::Absent | RecordCheck::Conflict => {
            return CreateWithFdOutcome::Indeterminate;
        }
        RecordCheck::Failed => return CreateWithFdOutcome::MayHaveChanged,
    };
    if record_bytes.as_slice() != request.record_bytes() {
        return CreateWithFdOutcome::Indeterminate;
    }
    let entries = match enumerate_entries(&root_fd) {
        Ok(entries) => entries,
        Err(()) => return CreateWithFdOutcome::MayHaveChanged,
    };
    let record_only = matches!(
        &entries,
        FreshRootEntries::One(entry)
            if entry.as_os_str().as_bytes() == ROOT_RECORD_LEAF.as_bytes()
    );
    if !record_only {
        return CreateWithFdOutcome::Indeterminate;
    }
    for guard in request.guard_leaves() {
        match leaf_presence(&base_fd, guard) {
            Ok(LeafPresence::Absent) => {}
            Ok(LeafPresence::Present) => return CreateWithFdOutcome::Indeterminate,
            Err(_) => return CreateWithFdOutcome::MayHaveChanged,
        }
    }
    hook(CreatePoint::BeforeFinalVerify);
    let directory = match check_directory(&root_fd, &base_fd, request.target_leaf()) {
        DirectoryCheck::Valid(directory) => directory,
        DirectoryCheck::Conflict => return CreateWithFdOutcome::Indeterminate,
        DirectoryCheck::Failed => return CreateWithFdOutcome::MayHaveChanged,
    };
    if cancel.is_cancelled() {
        return CreateWithFdOutcome::MayHaveChanged;
    }
    let Some(record) = record_observation(record_bytes) else {
        return CreateWithFdOutcome::Indeterminate;
    };
    let observation = assemble_observation(
        entries,
        record,
        [FreshRootGuardState::Absent; 2],
        directory,
        true,
        true,
    );
    CreateWithFdOutcome::Created(CreatedWithFd {
        observation,
        root_fd,
        base_fd,
    })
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
fn mkdir_failure(error: Errno) -> CreateWithFdOutcome {
    match error {
        Errno::ACCESS | Errno::PERM => {
            CreateWithFdOutcome::RefusedNoChange(FreshRootRefusal::BasePermissionDenied)
        }
        Errno::ROFS
        | Errno::NOSPC
        | Errno::DQUOT
        | Errno::NAMETOOLONG
        | Errno::NOENT
        | Errno::NOTDIR => CreateWithFdOutcome::RefusedNoChange(FreshRootRefusal::BaseUnavailable),
        _ => CreateWithFdOutcome::MayHaveChanged,
    }
}
