//! Read-only existing-root verification. This module deliberately has no
//! variant capable of returning `MayHaveChanged`; the public adapter maps
//! only `Authorized`, `Refused` and `Indeterminate`.

use std::os::fd::OwnedFd;
use std::panic::{AssertUnwindSafe, catch_unwind};

use nekooffice_storage::fresh_root::{CancelFlag, FreshRootRequest, ROOT_RECORD_LEAF};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat, fstat, openat, statat};
use rustix::io::Errno;

use crate::linux_file_observation::stat_signature;
use crate::linux_fresh_root::{
    BaseOpenFailure, DirectoryCheck, LeafPresence, RecordCheck, check_directory, leaf_presence,
    open_base, read_record,
};

use super::{
    RootIdentity, VerificationGeneration, VerifiedRoot, VerifiedRootOutcome, VerifiedRootRefusal,
    owner_matches_euid,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VerifyPoint {
    AfterOpenTarget,
    AfterReadRecord,
    BeforeFinalVerify,
    AfterFinalBaseIdentity,
}

pub(super) enum VerifyResult {
    Authorized(VerifiedRoot),
    Refused(VerifiedRootRefusal),
    Indeterminate,
}

impl VerifyResult {
    fn into_outcome(self) -> VerifiedRootOutcome {
        match self {
            Self::Authorized(root) => VerifiedRootOutcome::Authorized(root),
            Self::Refused(refusal) => VerifiedRootOutcome::Refused(refusal),
            Self::Indeterminate => VerifiedRootOutcome::Indeterminate,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RecordValidation {
    Valid,
    Invalid,
    Mismatch,
    IoFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RecordPoint {
    AfterRead,
}

pub(super) fn verify_existing(
    request: &FreshRootRequest,
    generation: VerificationGeneration,
    cancel: &CancelFlag,
) -> VerifiedRootOutcome {
    match catch_unwind(AssertUnwindSafe(|| {
        verify_impl(request, generation, cancel, |_| {})
    })) {
        Ok(result) => result.into_outcome(),
        Err(_) => VerifiedRootOutcome::Indeterminate,
    }
}

#[cfg(test)]
pub(super) fn verify_with_hook(
    request: &FreshRootRequest,
    generation: VerificationGeneration,
    cancel: &CancelFlag,
    hook: impl FnMut(VerifyPoint),
) -> VerifiedRootOutcome {
    match catch_unwind(AssertUnwindSafe(|| {
        verify_impl(request, generation, cancel, hook)
    })) {
        Ok(result) => result.into_outcome(),
        Err(_) => VerifiedRootOutcome::Indeterminate,
    }
}

fn verify_impl(
    request: &FreshRootRequest,
    generation: VerificationGeneration,
    cancel: &CancelFlag,
    mut hook: impl FnMut(VerifyPoint),
) -> VerifyResult {
    if cancel.is_cancelled() {
        return VerifyResult::Refused(VerifiedRootRefusal::Cancelled);
    }
    let base_fd = match open_base(request.base()) {
        Ok(fd) => fd,
        Err(failure) => return VerifyResult::Refused(base_refusal(failure)),
    };
    if cancel.is_cancelled() {
        return VerifyResult::Refused(VerifiedRootRefusal::Cancelled);
    }
    if let Some(outcome) = guards_absent(&base_fd, request) {
        return outcome;
    }
    let initial_base_identity = match base_identity(&base_fd) {
        Some(identity) => identity,
        None => return VerifyResult::Indeterminate,
    };
    let root_fd = match openat(
        &base_fd,
        request.target_leaf(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => {
            return VerifyResult::Refused(VerifiedRootRefusal::TargetMissing);
        }
        Err(Errno::LOOP | Errno::NOTDIR | Errno::ISDIR | Errno::ACCESS | Errno::PERM) => {
            return VerifyResult::Refused(VerifiedRootRefusal::TargetUnsafe);
        }
        Err(_) => return VerifyResult::Indeterminate,
    };
    hook(VerifyPoint::AfterOpenTarget);
    if cancel.is_cancelled() {
        return VerifyResult::Refused(VerifiedRootRefusal::Cancelled);
    }
    let directory = match check_directory(&root_fd, &base_fd, request.target_leaf()) {
        DirectoryCheck::Valid(directory) => directory,
        DirectoryCheck::Conflict => {
            return VerifyResult::Refused(VerifiedRootRefusal::TargetUnsafe);
        }
        DirectoryCheck::Failed => return VerifyResult::Indeterminate,
    };
    let identity = RootIdentity::from_observation(directory);
    match validate_record(&root_fd, request.record_bytes()) {
        RecordValidation::Valid => {}
        RecordValidation::Invalid => {
            return VerifyResult::Refused(VerifiedRootRefusal::RecordInvalid);
        }
        RecordValidation::Mismatch => {
            return VerifyResult::Refused(VerifiedRootRefusal::RecordMismatch);
        }
        RecordValidation::IoFailed => return VerifyResult::Indeterminate,
    }
    hook(VerifyPoint::AfterReadRecord);
    if cancel.is_cancelled() {
        return VerifyResult::Refused(VerifiedRootRefusal::Cancelled);
    }
    if let Some(outcome) = guards_absent(&base_fd, request) {
        return outcome;
    }
    hook(VerifyPoint::BeforeFinalVerify);
    let final_directory = match check_directory(&root_fd, &base_fd, request.target_leaf()) {
        DirectoryCheck::Valid(directory) => directory,
        DirectoryCheck::Conflict => {
            return VerifyResult::Refused(VerifiedRootRefusal::TargetUnsafe);
        }
        DirectoryCheck::Failed => return VerifyResult::Indeterminate,
    };
    if RootIdentity::from_observation(final_directory) != identity {
        return VerifyResult::Refused(VerifiedRootRefusal::TargetUnsafe);
    }
    match validate_record(&root_fd, request.record_bytes()) {
        RecordValidation::Valid => {}
        RecordValidation::Invalid => {
            return VerifyResult::Refused(VerifiedRootRefusal::RecordInvalid);
        }
        RecordValidation::Mismatch => {
            return VerifyResult::Refused(VerifiedRootRefusal::RecordMismatch);
        }
        RecordValidation::IoFailed => return VerifyResult::Indeterminate,
    }
    if cancel.is_cancelled() {
        return VerifyResult::Refused(VerifiedRootRefusal::Cancelled);
    }
    // The initial base fd may still refer to an old directory after a
    // transaction-time rename/replacement. Reopen the requested base path,
    // prove identity, and rerun the path-vs-fd directory check with it.
    let reopened_base = match open_base(request.base()) {
        Ok(fd) => fd,
        Err(failure) => return VerifyResult::Refused(base_refusal(failure)),
    };
    let reopened_base_identity = match base_identity(&reopened_base) {
        Some(identity) => identity,
        None => return VerifyResult::Indeterminate,
    };
    if reopened_base_identity != initial_base_identity {
        return VerifyResult::Refused(VerifiedRootRefusal::TargetUnsafe);
    }
    let final_directory = match check_directory(&root_fd, &reopened_base, request.target_leaf()) {
        DirectoryCheck::Valid(directory) => directory,
        DirectoryCheck::Conflict => {
            return VerifyResult::Refused(VerifiedRootRefusal::TargetUnsafe);
        }
        DirectoryCheck::Failed => return VerifyResult::Indeterminate,
    };
    if RootIdentity::from_observation(final_directory) != identity {
        return VerifyResult::Refused(VerifiedRootRefusal::TargetUnsafe);
    }
    match validate_record(&root_fd, request.record_bytes()) {
        RecordValidation::Valid => {}
        RecordValidation::Invalid => {
            return VerifyResult::Refused(VerifiedRootRefusal::RecordInvalid);
        }
        RecordValidation::Mismatch => {
            return VerifyResult::Refused(VerifiedRootRefusal::RecordMismatch);
        }
        RecordValidation::IoFailed => return VerifyResult::Indeterminate,
    }
    if let Some(outcome) = guards_absent(&reopened_base, request) {
        return outcome;
    }
    hook(VerifyPoint::AfterFinalBaseIdentity);
    if cancel.is_cancelled() {
        return VerifyResult::Refused(VerifiedRootRefusal::Cancelled);
    }
    VerifyResult::Authorized(VerifiedRoot::from_parts(
        root_fd,
        identity,
        generation,
        reopened_base_identity,
        request,
    ))
}

fn base_identity(fd: &OwnedFd) -> Option<RootIdentity> {
    fstat(fd)
        .ok()
        .and_then(|stat| RootIdentity::from_stat(&stat))
}

fn guards_absent(base_fd: &OwnedFd, request: &FreshRootRequest) -> Option<VerifyResult> {
    for guard in request.guard_leaves() {
        match leaf_presence(base_fd, guard) {
            Ok(LeafPresence::Absent) => {}
            Ok(LeafPresence::Present) => {
                return Some(VerifyResult::Refused(VerifiedRootRefusal::GuardPresent));
            }
            Err(_) => return Some(VerifyResult::Indeterminate),
        }
    }
    None
}

pub(super) fn base_refusal(failure: BaseOpenFailure) -> VerifiedRootRefusal {
    match failure {
        BaseOpenFailure::Missing => VerifiedRootRefusal::BaseMissing,
        BaseOpenFailure::NotDirectory => VerifiedRootRefusal::BaseNotDirectory,
        BaseOpenFailure::PermissionDenied => VerifiedRootRefusal::BasePermissionDenied,
        BaseOpenFailure::Unavailable => VerifiedRootRefusal::BaseUnavailable,
        BaseOpenFailure::UnsafeBase => VerifiedRootRefusal::UnsafeBase,
        BaseOpenFailure::Unsupported => VerifiedRootRefusal::Unsupported,
    }
}

/// Bounded regular/no-follow record read plus owner/mode and stable-identity
/// checks. Full pre/post `stat_signature` comparison catches same-size in-place
/// rewrites and metadata changes between stat/read/stat.
pub(super) fn validate_record(root_fd: &OwnedFd, expected: &[u8]) -> RecordValidation {
    validate_record_impl(root_fd, expected, |_| {})
}

#[cfg(test)]
pub(super) fn validate_record_with_hook(
    root_fd: &OwnedFd,
    expected: &[u8],
    hook: impl FnMut(RecordPoint),
) -> RecordValidation {
    validate_record_impl(root_fd, expected, hook)
}

fn validate_record_impl(
    root_fd: &OwnedFd,
    expected: &[u8],
    mut hook: impl FnMut(RecordPoint),
) -> RecordValidation {
    let before = match statat(root_fd, ROOT_RECORD_LEAF, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return RecordValidation::Invalid,
        Err(_) => return RecordValidation::IoFailed,
    };
    if !record_metadata_ok(&before) {
        return RecordValidation::Invalid;
    }
    let before_signature = stat_signature(&before);
    let bytes = match read_record(root_fd) {
        RecordCheck::Present(bytes) => bytes,
        RecordCheck::Absent | RecordCheck::Conflict => return RecordValidation::Invalid,
        RecordCheck::Failed => return RecordValidation::IoFailed,
    };
    if bytes.as_slice() != expected {
        return RecordValidation::Mismatch;
    }
    hook(RecordPoint::AfterRead);
    let after = match statat(root_fd, ROOT_RECORD_LEAF, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(_) => return RecordValidation::Invalid,
    };
    if !record_metadata_ok(&after)
        || stat_signature(&after) != before_signature
        || after.st_size != bytes.len() as i64
    {
        return RecordValidation::Invalid;
    }
    RecordValidation::Valid
}

fn record_metadata_ok(stat: &Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
        && owner_matches_euid(stat.st_uid)
        && stat.st_mode & 0o077 == 0
}
