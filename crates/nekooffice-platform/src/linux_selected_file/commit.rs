//! Parent-relative leaf check plus create-only commit execution.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use nekooffice_storage::selected_file::{
    CancelFlag, SelectedFileWriteOutcome, SelectedFileWriteRequest,
};
use nekooffice_storage::{Baseline, Candidate, CommitAttempt, CommitPort, CommitRequest};
use rustix::fs::{AtFlags, statat};
use rustix::io::Errno;

use super::mapping::{attempt_id_for, map_outcome};
use super::open::{open_parent_with, raw_openat2};
use crate::LinuxFileCommitPort;

pub(super) fn write_new_file(
    request: &SelectedFileWriteRequest,
    cancel: &CancelFlag,
) -> SelectedFileWriteOutcome {
    write_with_open(request, cancel, raw_openat2)
}

/// Production and test seam: `open` is the only way the parent fd is acquired,
/// so an unsupported `openat2` returns before any leaf check or creation.
pub(super) fn write_with_open(
    request: &SelectedFileWriteRequest,
    cancel: &CancelFlag,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> SelectedFileWriteOutcome {
    let parent_fd = match open_parent_with(request.target().parent_raw(), open) {
        Ok(parent_fd) => parent_fd,
        Err(outcome) => return outcome,
    };
    // Any existing leaf (regular, directory, symlink, FIFO, socket, device)
    // is reported as `TargetExists` without opening or following it. The
    // commit port itself reports non-regular existing leaves as unreadable,
    // which would misclassify them as conflicts and would otherwise open a
    // FIFO; a metadata-only lstat relative to the opened parent avoids both.
    match leaf_presence(&parent_fd, request.target().leaf_str()) {
        Ok(LeafPresence::Absent) => {}
        Ok(LeafPresence::Present) => return SelectedFileWriteOutcome::TargetExists,
        Err(outcome) => return outcome,
    }
    let mut port = match LinuxFileCommitPort::from_directory(parent_fd, request.target().leaf_str())
    {
        Ok(port) => port,
        Err(_) => return SelectedFileWriteOutcome::Unavailable,
    };
    commit_with_port(request, &mut port, cancel)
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
