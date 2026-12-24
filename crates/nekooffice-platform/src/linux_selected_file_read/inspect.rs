//! Bounded read-only inspection of one selected existing Markdown file.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;

use nekooffice_storage::Fingerprint;
use nekooffice_storage::selected_file::{CancelFlag, CreatedFileBaseline, MAX_SELECTED_FILE_BYTES};
use nekooffice_storage::selected_file_read::{
    SelectedFileObjectId, SelectedFileReadOutcome as Outcome, SelectedFileReadRequest,
    SelectedFileReadSnapshot,
};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, fstat, openat, statat};
use rustix::io::Errno;
use sha2::{Digest, Sha256};

use super::mapping::{
    map_leaf_open_error, map_leaf_stat_error, map_parent_open_error, map_post_stat_error,
};
use crate::linux_file_observation::{hex_encode, stat_signature, target_identity};
use crate::linux_file_open::raw_openat2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HookPoint {
    AfterParentOpen,
    AfterStat,
    AfterOpen,
    DuringRead,
    BeforePostFstat,
    BeforePostStat,
    AfterPostStat,
}

pub(super) enum BoundedRead {
    Complete {
        bytes: Vec<u8>,
        fingerprint: Fingerprint,
    },
    Changed,
    Cancelled,
    Failed,
}

fn open_parent_with(
    parent: &OsStr,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> Result<OwnedFd, Outcome> {
    open(parent).map_err(map_parent_open_error)
}

/// Read at most MAX_SELECTED_FILE_BYTES + 1 bytes while hashing. Crossing the
/// bound during a read is a changed file, never a stable oversized snapshot.
pub(super) fn read_bounded<R: Read>(
    reader: &mut R,
    initial_len: usize,
    cancel: &CancelFlag,
    mut on_chunk: impl FnMut(),
) -> BoundedRead {
    let mut bytes = Vec::with_capacity(initial_len.min(MAX_SELECTED_FILE_BYTES));
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    let mut total = 0usize;
    loop {
        if cancel.is_cancelled() {
            return BoundedRead::Cancelled;
        }
        let remaining = MAX_SELECTED_FILE_BYTES
            .saturating_add(1)
            .saturating_sub(total);
        if remaining == 0 {
            return BoundedRead::Changed;
        }
        let limit = remaining.min(buffer.len());
        let read = match reader.read(&mut buffer[..limit]) {
            Ok(0) => break,
            Ok(read) => read,
            Err(_) => return BoundedRead::Failed,
        };
        let Some(next) = total.checked_add(read) else {
            return BoundedRead::Changed;
        };
        if next > MAX_SELECTED_FILE_BYTES {
            return BoundedRead::Changed;
        }
        total = next;
        bytes.extend_from_slice(&buffer[..read]);
        hasher.update(&buffer[..read]);
        on_chunk();
        if cancel.is_cancelled() {
            return BoundedRead::Cancelled;
        }
    }
    if cancel.is_cancelled() {
        return BoundedRead::Cancelled;
    }
    BoundedRead::Complete {
        bytes,
        fingerprint: Fingerprint(hex_encode(hasher.finalize().as_slice())),
    }
}

pub(super) fn read_existing(request: &SelectedFileReadRequest, cancel: &CancelFlag) -> Outcome {
    read_with_open_hooks(request, cancel, raw_openat2, |_| {})
}

pub(super) fn read_with_open_hooks<O, H>(
    request: &SelectedFileReadRequest,
    cancel: &CancelFlag,
    open: O,
    mut hook: H,
) -> Outcome
where
    O: FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
    H: FnMut(HookPoint),
{
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    let parent_fd = match open_parent_with(request.target().parent_raw(), open) {
        Ok(fd) => fd,
        Err(outcome) => return outcome,
    };
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    hook(HookPoint::AfterParentOpen);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }

    let path_stat = match statat(
        &parent_fd,
        request.target().leaf_str(),
        AtFlags::SYMLINK_NOFOLLOW,
    ) {
        Ok(stat) => stat,
        Err(error) => return map_leaf_stat_error(error),
    };
    if FileType::from_raw_mode(path_stat.st_mode) != FileType::RegularFile {
        return Outcome::Unsafe;
    }
    if path_stat.st_size < 0 {
        return Outcome::Changed;
    }
    if path_stat.st_size as u64 > MAX_SELECTED_FILE_BYTES as u64 {
        return Outcome::TooLarge;
    }
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    hook(HookPoint::AfterStat);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }

    let fd = match openat(
        &parent_fd,
        request.target().leaf_str(),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(error) => return map_leaf_open_error(error),
    };
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    hook(HookPoint::AfterOpen);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }

    let mut file = File::from(fd);
    let opened_stat = match fstat(&file) {
        Ok(stat) => stat,
        Err(_) => return Outcome::Failed,
    };
    if FileType::from_raw_mode(opened_stat.st_mode) != FileType::RegularFile {
        return Outcome::Unsafe;
    }
    if opened_stat.st_dev != path_stat.st_dev || opened_stat.st_ino != path_stat.st_ino {
        return Outcome::Changed;
    }
    if opened_stat.st_size < 0 || opened_stat.st_size as u64 > MAX_SELECTED_FILE_BYTES as u64 {
        return Outcome::Changed;
    }
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    let start_signature = stat_signature(&opened_stat);
    let start_nlink = opened_stat.st_nlink;
    let initial_len = usize::try_from(opened_stat.st_size).unwrap_or(MAX_SELECTED_FILE_BYTES);

    let (bytes, fingerprint) = match read_bounded(&mut file, initial_len, cancel, || {
        hook(HookPoint::DuringRead)
    }) {
        BoundedRead::Complete { bytes, fingerprint } => (bytes, fingerprint),
        BoundedRead::Changed => return Outcome::Changed,
        BoundedRead::Cancelled => return Outcome::Cancelled,
        BoundedRead::Failed => return Outcome::Failed,
    };
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    hook(HookPoint::BeforePostFstat);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }

    let end_stat = match fstat(&file) {
        Ok(stat) => stat,
        Err(_) => return Outcome::Failed,
    };
    if FileType::from_raw_mode(end_stat.st_mode) != FileType::RegularFile {
        return Outcome::Unsafe;
    }
    if stat_signature(&end_stat) != start_signature || end_stat.st_nlink != start_nlink {
        return Outcome::Changed;
    }
    hook(HookPoint::BeforePostStat);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }

    let post_stat = match statat(
        &parent_fd,
        request.target().leaf_str(),
        AtFlags::SYMLINK_NOFOLLOW,
    ) {
        Ok(stat) => stat,
        Err(error) => return map_post_stat_error(error),
    };
    if FileType::from_raw_mode(post_stat.st_mode) != FileType::RegularFile {
        return Outcome::Unsafe;
    }
    if post_stat.st_dev != opened_stat.st_dev
        || post_stat.st_ino != opened_stat.st_ino
        || post_stat.st_nlink != start_nlink
        || stat_signature(&post_stat) != start_signature
    {
        return Outcome::Changed;
    }
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    hook(HookPoint::AfterPostStat);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }

    let identity = target_identity(&opened_stat);
    let baseline = match CreatedFileBaseline::new(identity.clone(), fingerprint) {
        Ok(baseline) => baseline,
        Err(_) => return Outcome::Failed,
    };
    let object = match SelectedFileObjectId::new(identity) {
        Ok(object) => object,
        Err(_) => return Outcome::Failed,
    };
    match SelectedFileReadSnapshot::new(bytes, object, baseline) {
        Ok(snapshot) => Outcome::Read(snapshot),
        Err(_) => Outcome::Failed,
    }
}
