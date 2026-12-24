//! Parent-relative leaf check plus create-only commit execution.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use nekooffice_storage::selected_file::{
    CancelFlag, CreatedFileBaseline, SelectedFileCreation, SelectedFileWriteOutcome,
    SelectedFileWriteRequest,
};
use nekooffice_storage::{
    Baseline, Candidate, CommitAttempt, CommitOutcome, CommitPort, CommitRequest,
};
use rustix::fs::{AtFlags, statat};
use rustix::io::Errno;

use super::mapping::{attempt_id_for, create_attempt_id_for, map_outcome};
use super::open::{open_parent_with, raw_openat2};
use crate::LinuxFileCommitPort;
use crate::linux_file_commit::CommittedObservationSource;

pub(super) fn write_new_file(
    request: &SelectedFileWriteRequest,
    cancel: &CancelFlag,
) -> SelectedFileWriteOutcome {
    write_with_open(request, cancel, raw_openat2)
}

pub(super) fn write_new_file_with_baseline(
    request: &SelectedFileWriteRequest,
    cancel: &CancelFlag,
) -> SelectedFileCreation {
    write_with_open_baseline(request, cancel, raw_openat2)
}

fn prepare_create_port(
    request: &SelectedFileWriteRequest,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> Result<LinuxFileCommitPort, SelectedFileWriteOutcome> {
    let parent_fd = open_parent_with(request.target().parent_raw(), open)?;
    // Any existing leaf (regular, directory, symlink, FIFO, socket, device)
    // is reported as `TargetExists` without opening or following it. The
    // commit port itself reports non-regular existing leaves as unreadable,
    // which would misclassify them as conflicts and would otherwise open a
    // FIFO; a metadata-only lstat relative to the opened parent avoids both.
    match leaf_presence(&parent_fd, request.target().leaf_str()) {
        Ok(LeafPresence::Absent) => {}
        Ok(LeafPresence::Present) => return Err(SelectedFileWriteOutcome::TargetExists),
        Err(outcome) => return Err(outcome),
    }
    LinuxFileCommitPort::from_directory(parent_fd, request.target().leaf_str())
        .map_err(|_| SelectedFileWriteOutcome::Unavailable)
}

/// Production and test seam: `open` is the only way the parent fd is acquired,
/// so an unsupported `openat2` returns before any leaf check or creation.
pub(super) fn write_with_open(
    request: &SelectedFileWriteRequest,
    cancel: &CancelFlag,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> SelectedFileWriteOutcome {
    let mut port = match prepare_create_port(request, open) {
        Ok(port) => port,
        Err(outcome) => return outcome,
    };
    commit_with_port(request, &mut port, cancel)
}

pub(super) fn write_with_open_baseline(
    request: &SelectedFileWriteRequest,
    cancel: &CancelFlag,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> SelectedFileCreation {
    let mut port = match prepare_create_port(request, open) {
        Ok(port) => port,
        Err(outcome) => return SelectedFileCreation::not_created(outcome),
    };
    commit_with_port_with_baseline(request, &mut port, cancel)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeafPresence {
    Absent,
    Present,
}

fn leaf_presence(
    parent_fd: &OwnedFd,
    leaf: &str,
) -> Result<LeafPresence, SelectedFileWriteOutcome> {
    match statat(parent_fd, leaf, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => Ok(LeafPresence::Present),
        Err(Errno::NOENT) => Ok(LeafPresence::Absent),
        Err(error) => Err(classify_leaf_error(error)),
    }
}

fn classify_leaf_error(error: Errno) -> SelectedFileWriteOutcome {
    match error {
        Errno::ACCESS | Errno::PERM => SelectedFileWriteOutcome::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => SelectedFileWriteOutcome::Unsupported,
        _ => SelectedFileWriteOutcome::Unavailable,
    }
}

/// Drive the shared create-only state machine with an `Absent` baseline,
/// the request bytes and the deterministic attempt id. Cancellation is polled
/// by the state machine at command boundaries only.
pub(super) fn commit_with_port<P: CommitPort + ?Sized>(
    request: &SelectedFileWriteRequest,
    port: &mut P,
    cancel: &CancelFlag,
) -> SelectedFileWriteOutcome {
    let commit_request = CommitRequest {
        attempt: attempt_id_for(request.attempt()),
        baseline: Baseline::Absent,
        lease: None,
        candidate: Candidate(request.bytes().to_vec()),
    };
    let attempt = CommitAttempt::execute(commit_request, port, || cancel.is_cancelled());
    map_outcome(attempt.outcome())
}

/// Create-with-baseline variant: the old copy mapping remains untouched, while
/// this path consumes the exact confirmed observation of the same attempt. A
/// committed attempt without that observation is never reported as Created.
pub(super) fn commit_with_port_with_baseline<P>(
    request: &SelectedFileWriteRequest,
    port: &mut P,
    cancel: &CancelFlag,
) -> SelectedFileCreation
where
    P: CommitPort + CommittedObservationSource,
{
    let attempt_id = create_attempt_id_for(request.attempt());
    let commit_request = CommitRequest {
        attempt: attempt_id.clone(),
        baseline: Baseline::Absent,
        lease: None,
        candidate: Candidate(request.bytes().to_vec()),
    };
    let attempt = CommitAttempt::execute(commit_request, port, || cancel.is_cancelled());
    match attempt.outcome() {
        Some(CommitOutcome::Committed(_)) => match port.take_committed_observation(&attempt_id) {
            Some((identity, content)) => match CreatedFileBaseline::new(identity, content) {
                Ok(baseline) => SelectedFileCreation::created(baseline),
                Err(_) => SelectedFileCreation::not_created(SelectedFileWriteOutcome::Unconfirmed),
            },
            None => SelectedFileCreation::not_created(SelectedFileWriteOutcome::Unconfirmed),
        },
        _ => SelectedFileCreation::not_created(map_outcome(attempt.outcome())),
    }
}
