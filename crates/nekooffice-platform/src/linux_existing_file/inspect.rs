//! Read-only inspection of one existing target against a creation baseline.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;

use nekooffice_storage::Fingerprint;
use nekooffice_storage::existing_file::{
    ExistingFileCheckOutcome as Outcome, ExistingFileCheckRequest, MAX_EXISTING_FILE_BYTES,
};
use nekooffice_storage::selected_file::CancelFlag;
use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat, fstat, openat, statat};
use rustix::io::Errno;
use sha2::{Digest, Sha256};

use super::mapping::{map_leaf_open_error, map_leaf_stat_error, map_post_stat_error};
use super::open::open_parent_with;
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

pub(super) enum HashOutcome {
    Hashed(Fingerprint),
    TooLarge,
    Cancelled,
    Failed,
}

pub(super) fn read_bounded<R: Read>(
    reader: &mut R,
    cancel: &CancelFlag,
    mut on_chunk: impl FnMut(),
) -> HashOutcome {
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    let mut total = 0usize;
    loop {
        if cancel.is_cancelled() {
            return HashOutcome::Cancelled;
        }
        let remaining = MAX_EXISTING_FILE_BYTES
            .saturating_add(1)
            .saturating_sub(total);
        if remaining == 0 {
            return HashOutcome::TooLarge;
        }
        let limit = remaining.min(buffer.len());
        let read = match reader.read(&mut buffer[..limit]) {
            Ok(0) => break,
            Ok(read) => read,
            Err(_) => return HashOutcome::Failed,
        };
        total += read;
        if total > MAX_EXISTING_FILE_BYTES {
            return HashOutcome::TooLarge;
        }
        hasher.update(&buffer[..read]);
        on_chunk();
        if cancel.is_cancelled() {
            return HashOutcome::Cancelled;
        }
    }
    HashOutcome::Hashed(Fingerprint(hex_encode(hasher.finalize().as_slice())))
}

pub(super) fn check_existing(request: &ExistingFileCheckRequest, cancel: &CancelFlag) -> Outcome {
    check_with_open_hooks(request, cancel, raw_openat2, |_| {})
}

pub(super) fn check_with_open_hooks<O, H>(
    request: &ExistingFileCheckRequest,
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
    if FileType::from_raw_mode(path_stat.st_mode) != FileType::RegularFile
        || path_stat.st_nlink != 1
    {
        return Outcome::Unsafe;
    }
    if oversize(&path_stat) {
        return Outcome::Changed;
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
    if FileType::from_raw_mode(opened_stat.st_mode) != FileType::RegularFile
        || opened_stat.st_nlink != 1
    {
        return Outcome::Unsafe;
    }
    if opened_stat.st_dev != path_stat.st_dev || opened_stat.st_ino != path_stat.st_ino {
        return Outcome::Changed;
    }
    if oversize(&opened_stat) {
        return Outcome::Changed;
    }
    let start_signature = stat_signature(&opened_stat);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }

    let fingerprint = match read_bounded(&mut file, cancel, || hook(HookPoint::DuringRead)) {
        HashOutcome::Hashed(fingerprint) => fingerprint,
        HashOutcome::TooLarge => return Outcome::Changed,
        HashOutcome::Cancelled => return Outcome::Cancelled,
        HashOutcome::Failed => return Outcome::Failed,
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
    if end_stat.st_nlink != 1 || stat_signature(&end_stat) != start_signature {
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
    if FileType::from_raw_mode(post_stat.st_mode) != FileType::RegularFile
        || post_stat.st_nlink != 1
    {
        return Outcome::Unsafe;
    }
    if post_stat.st_dev != opened_stat.st_dev
        || post_stat.st_ino != opened_stat.st_ino
        || stat_signature(&post_stat) != start_signature
    {
        return Outcome::Changed;
    }
    hook(HookPoint::AfterPostStat);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }

    if target_identity(&opened_stat) == *request.baseline().identity()
        && fingerprint == *request.baseline().content()
    {
        Outcome::MatchesBaseline
    } else {
        Outcome::Changed
    }
}

fn oversize(stat: &Stat) -> bool {
    stat.st_size < 0 || stat.st_size as u64 > MAX_EXISTING_FILE_BYTES as u64
}
