//! Verified-root creation: reuse the single fresh-root create-only transaction
//! and keep its final opened directory fd. Before mkdir only provable no-change
//! refusals exist; after mkdir every failure/conflict/cancel/panic maps to
//! `MayHaveChanged` without deleting residue or retrying.

use std::os::fd::OwnedFd;
use std::panic::{AssertUnwindSafe, catch_unwind};

use nekooffice_storage::fresh_root::{CancelFlag, FreshRootRefusal, FreshRootRequest};

#[cfg(test)]
use crate::linux_fresh_root::create::{
    CreatePoint, create_with_fd_with_hook, create_with_fd_with_unconfirmed_commit,
};
use crate::linux_fresh_root::create::{CreateWithFdOutcome, CreatedWithFd, create_with_fd};
use crate::linux_fresh_root::{
    DirectoryCheck, LeafPresence, check_directory, leaf_presence, open_base,
};
use rustix::fs::fstat;

use super::verify::{RecordValidation, validate_record};
use super::{
    RootIdentity, VerificationGeneration, VerifiedRoot, VerifiedRootOutcome, VerifiedRootRefusal,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AuthorizePoint {
    Entry,
    AfterChecks,
    BeforeFromParts,
}

pub(super) fn create_fresh(
    request: &FreshRootRequest,
    generation: VerificationGeneration,
    cancel: &CancelFlag,
) -> VerifiedRootOutcome {
    finish_create(
        create_with_fd(request, cancel),
        request,
        generation,
        cancel,
        |_| {},
    )
}

#[cfg(test)]
pub(super) fn create_fresh_with_hook(
    request: &FreshRootRequest,
    generation: VerificationGeneration,
    cancel: &CancelFlag,
    hook: impl FnMut(CreatePoint),
) -> VerifiedRootOutcome {
    finish_create(
        create_with_fd_with_hook(request, cancel, hook),
        request,
        generation,
        cancel,
        |_| {},
    )
}

#[cfg(test)]
pub(super) fn create_fresh_with_authorize_hook(
    request: &FreshRootRequest,
    generation: VerificationGeneration,
    cancel: &CancelFlag,
    hook: impl FnMut(AuthorizePoint),
) -> VerifiedRootOutcome {
    finish_create(
        create_with_fd(request, cancel),
        request,
        generation,
        cancel,
        hook,
    )
}

#[cfg(test)]
pub(super) fn create_fresh_with_unconfirmed_commit(
    request: &FreshRootRequest,
    generation: VerificationGeneration,
    cancel: &CancelFlag,
) -> VerifiedRootOutcome {
    finish_create(
        create_with_fd_with_unconfirmed_commit(request, cancel, |_| {}),
        request,
        generation,
        cancel,
        |_| {},
    )
}

fn finish_create(
    outcome: CreateWithFdOutcome,
    request: &FreshRootRequest,
    generation: VerificationGeneration,
    cancel: &CancelFlag,
    mut authorize_hook: impl FnMut(AuthorizePoint),
) -> VerifiedRootOutcome {
    match outcome {
        CreateWithFdOutcome::Created(created) => {
            // The authorize half owns already-created residue: any cancellation
            // after Created, or any panic here, must fail closed as MayHaveChanged.
            match catch_unwind(AssertUnwindSafe(|| {
                authorize(created, request, generation, cancel, &mut authorize_hook)
            })) {
                Ok(outcome) => outcome,
                Err(_) => VerifiedRootOutcome::MayHaveChanged,
            }
        }
        CreateWithFdOutcome::RefusedNoChange(reason) => {
            VerifiedRootOutcome::Refused(map_fresh_refusal(reason))
        }
        CreateWithFdOutcome::AlreadyPresent => {
            VerifiedRootOutcome::Refused(VerifiedRootRefusal::AlreadyPresent)
        }
        // Both may arise only after mkdir in the shared create transaction;
        // this mode never reports no-change for them.
        CreateWithFdOutcome::MayHaveChanged | CreateWithFdOutcome::Indeterminate => {
            VerifiedRootOutcome::MayHaveChanged
        }
    }
}

fn authorize(
    created: CreatedWithFd,
    request: &FreshRootRequest,
    generation: VerificationGeneration,
    cancel: &CancelFlag,
    hook: &mut impl FnMut(AuthorizePoint),
) -> VerifiedRootOutcome {
    if cancel.is_cancelled() {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    hook(AuthorizePoint::Entry);
    if cancel.is_cancelled() {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    let CreatedWithFd {
        observation,
        root_fd,
        base_fd,
    } = created;
    let identity = RootIdentity::from_observation(observation.directory());
    let original_base_identity = match base_identity(&base_fd) {
        Some(identity) => identity,
        None => return VerifiedRootOutcome::MayHaveChanged,
    };
    let directory = match check_directory(&root_fd, &base_fd, request.target_leaf()) {
        DirectoryCheck::Valid(directory) => directory,
        DirectoryCheck::Conflict | DirectoryCheck::Failed => {
            return VerifiedRootOutcome::MayHaveChanged;
        }
    };
    if RootIdentity::from_observation(directory) != identity {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    if !matches!(
        validate_record(&root_fd, request.record_bytes()),
        RecordValidation::Valid
    ) {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    if !guards_absent(&base_fd, request) {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    hook(AuthorizePoint::AfterChecks);
    if cancel.is_cancelled() {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    // The transaction used the original base fd; reopen the requested base
    // path and prove it still resolves to that same directory before issuing
    // a handle for any future path-relative use.
    let reopened_base = match open_base(request.base()) {
        Ok(fd) => fd,
        Err(_) => return VerifiedRootOutcome::MayHaveChanged,
    };
    let reopened_base_identity = match base_identity(&reopened_base) {
        Some(identity) => identity,
        None => return VerifiedRootOutcome::MayHaveChanged,
    };
    if reopened_base_identity != original_base_identity {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    let final_directory = match check_directory(&root_fd, &reopened_base, request.target_leaf()) {
        DirectoryCheck::Valid(directory) => directory,
        DirectoryCheck::Conflict | DirectoryCheck::Failed => {
            return VerifiedRootOutcome::MayHaveChanged;
        }
    };
    if RootIdentity::from_observation(final_directory) != identity {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    if !matches!(
        validate_record(&root_fd, request.record_bytes()),
        RecordValidation::Valid
    ) {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    if !guards_absent(&reopened_base, request) {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    hook(AuthorizePoint::BeforeFromParts);
    if cancel.is_cancelled() {
        return VerifiedRootOutcome::MayHaveChanged;
    }
    VerifiedRootOutcome::Authorized(VerifiedRoot::from_parts(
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

fn guards_absent(base_fd: &OwnedFd, request: &FreshRootRequest) -> bool {
    request
        .guard_leaves()
        .iter()
        .all(|guard| matches!(leaf_presence(base_fd, guard), Ok(LeafPresence::Absent)))
}

pub(super) fn map_fresh_refusal(reason: FreshRootRefusal) -> VerifiedRootRefusal {
    match reason {
        FreshRootRefusal::BaseMissing => VerifiedRootRefusal::BaseMissing,
        FreshRootRefusal::BaseNotDirectory => VerifiedRootRefusal::BaseNotDirectory,
        FreshRootRefusal::BasePermissionDenied => VerifiedRootRefusal::BasePermissionDenied,
        FreshRootRefusal::BaseUnavailable => VerifiedRootRefusal::BaseUnavailable,
        FreshRootRefusal::UnsafeBase => VerifiedRootRefusal::UnsafeBase,
        FreshRootRefusal::Unsupported => VerifiedRootRefusal::Unsupported,
        FreshRootRefusal::GuardPresent => VerifiedRootRefusal::GuardPresent,
        FreshRootRefusal::Cancelled => VerifiedRootRefusal::Cancelled,
    }
}
