//! NKO-129 fresh empty root protocol: binding re-exports, structural validation
//! and limited receipts. Public validation accepts only outcome values from the
//! trusted adapter; raw observations are DTOs, not authority.

use std::ffi::OsStr;
use std::fmt;
use std::os::unix::ffi::OsStrExt;

pub use nekooffice_storage::fresh_root::{
    CancelFlag, FRESH_ROOT_GUARD_COUNT, FreshRootCreateOutcome, FreshRootDirectoryObservation,
    FreshRootEntries, FreshRootEntry, FreshRootError, FreshRootGuardState, FreshRootObservation,
    FreshRootObserveOutcome, FreshRootPort, FreshRootRecordFile, FreshRootRecordObservation,
    FreshRootRefusal, FreshRootRequest, MAX_ROOT_RECORD_BYTES, MAX_ROOT_RECORD_READ_BYTES,
    MAX_ROOT_RECORD_TARGET_BYTES, MIN_ROOT_RECORD_TARGET_BYTES, ROOT_RECORD_LEAF,
};

mod binding;
mod codec;
pub use binding::{
    FreshRootBinding, FreshRootBindingError, FreshRootObservationBinding, MAX_TEXT_VERSION_BYTES,
};
pub use codec::{
    ROOT_RECORD_FLAGS, ROOT_RECORD_HEADER_BYTES, ROOT_RECORD_KIND_FRESH_EMPTY, ROOT_RECORD_MAGIC,
    ROOT_RECORD_SCHEMA_VERSION, RootRecord, RootRecordError,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshRootValidationError {
    RequestMismatch,
    NotCreatedConfirmed,
    NotObserved,
    GuardPresent,
    DirectoryNotDirectory,
    DirectoryOwnerMismatch,
    DirectoryIdentityMismatch,
    DirectoryPermissions,
    EntriesNotRecordOnly,
    RecordAbsent,
    RecordNotRegular,
    RecordInvalid(RootRecordError),
    RecordTargetMismatch,
    RecordBytesMismatch,
    BaseSyncNotConfirmed,
    CommitNotConfirmed,
}
impl fmt::Display for FreshRootValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}
impl std::error::Error for FreshRootValidationError {}

/// Limited structural receipt for one fully confirmed create. It proves the
/// observed directory identity and record match this binding only: no
/// durability after return, creator identity, global owner or service grant.
///
/// ```compile_fail,E0451
/// use nekooffice_migration::fresh_root::FreshRootReceipt;
/// let _ = FreshRootReceipt { binding: todo!(), directory: todo!() };
/// ```
///
/// ```compile_fail,E0277
/// fn requires_clone<T: Clone>() {}
/// requires_clone::<nekooffice_migration::fresh_root::FreshRootReceipt>();
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct FreshRootReceipt {
    binding: FreshRootBinding,
    directory: FreshRootDirectoryObservation,
}
impl FreshRootReceipt {
    pub fn binding(&self) -> &FreshRootBinding {
        &self.binding
    }
    pub fn directory(&self) -> FreshRootDirectoryObservation {
        self.directory
    }
    pub fn generation(&self) -> u64 {
        self.binding.generation()
    }
    pub fn epoch(&self) -> u64 {
        self.binding.epoch()
    }
}

/// Read-only structural observation of an existing record; never proof of
/// durability, recovery or creation and never convertible into a receipt.
///
/// ```compile_fail,E0451
/// use nekooffice_migration::fresh_root::ObservedEmptySnapshot;
/// let _ = ObservedEmptySnapshot { binding: todo!(), directory: todo!() };
/// ```
///
/// ```compile_fail,E0277
/// fn requires_clone<T: Clone>() {}
/// requires_clone::<nekooffice_migration::fresh_root::ObservedEmptySnapshot>();
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct ObservedEmptySnapshot {
    binding: FreshRootObservationBinding,
    directory: FreshRootDirectoryObservation,
}
impl ObservedEmptySnapshot {
    pub fn binding(&self) -> &FreshRootObservationBinding {
        &self.binding
    }
    pub fn directory(&self) -> FreshRootDirectoryObservation {
        self.directory
    }
}

fn validate_structure(
    expected_request: &FreshRootRequest,
    expected_target: &OsStr,
    request: &FreshRootRequest,
    observation: &FreshRootObservation,
) -> Result<(), FreshRootValidationError> {
    let same_positions = request.base() == expected_request.base()
        && request.target_leaf() == expected_request.target_leaf()
        && request.guard_leaves() == expected_request.guard_leaves();
    if !same_positions {
        return Err(FreshRootValidationError::RequestMismatch);
    }
    if observation.guards().contains(&FreshRootGuardState::Present) {
        return Err(FreshRootValidationError::GuardPresent);
    }
    let directory = observation.directory();
    if !directory.is_directory() {
        return Err(FreshRootValidationError::DirectoryNotDirectory);
    }
    if !directory.owner_matches_euid() {
        return Err(FreshRootValidationError::DirectoryOwnerMismatch);
    }
    if !directory.path_matches_fd() {
        return Err(FreshRootValidationError::DirectoryIdentityMismatch);
    }
    if directory.mode() & 0o077 != 0 {
        return Err(FreshRootValidationError::DirectoryPermissions);
    }
    let record_only = matches!(
        observation.entries(),
        FreshRootEntries::One(entry) if entry.as_os_str().as_bytes() == ROOT_RECORD_LEAF.as_bytes()
    );
    if !record_only {
        return Err(FreshRootValidationError::EntriesNotRecordOnly);
    }
    let FreshRootRecordObservation::Present(file) = observation.record() else {
        return Err(FreshRootValidationError::RecordAbsent);
    };
    if !file.regular() {
        return Err(FreshRootValidationError::RecordNotRegular);
    }
    let record =
        RootRecord::decode(file.bytes()).map_err(FreshRootValidationError::RecordInvalid)?;
    if record.target_raw() != expected_target.as_bytes() {
        return Err(FreshRootValidationError::RecordTargetMismatch);
    }
    if file.bytes() != request.record_bytes() {
        return Err(FreshRootValidationError::RecordBytesMismatch);
    }
    Ok(())
}

fn validate_created_observation(
    binding: &FreshRootBinding,
    request: &FreshRootRequest,
    observation: &FreshRootObservation,
) -> Result<FreshRootReceipt, FreshRootValidationError> {
    validate_structure(
        binding.request(),
        binding.target_raw(),
        request,
        observation,
    )?;
    if !observation.base_sync_confirmed() {
        return Err(FreshRootValidationError::BaseSyncNotConfirmed);
    }
    if !observation.commit_confirmed() {
        return Err(FreshRootValidationError::CommitNotConfirmed);
    }
    Ok(FreshRootReceipt {
        binding: binding.clone(),
        directory: observation.directory(),
    })
}

fn validate_observed_observation(
    binding: &FreshRootObservationBinding,
    request: &FreshRootRequest,
    observation: &FreshRootObservation,
) -> Result<ObservedEmptySnapshot, FreshRootValidationError> {
    validate_structure(
        binding.request(),
        binding.target_raw(),
        request,
        observation,
    )?;
    Ok(ObservedEmptySnapshot {
        binding: binding.clone(),
        directory: observation.directory(),
    })
}

/// Only a `CreatedConfirmed` outcome reaches created-observation validation;
/// raw observations are adapter DTOs and cannot be validated directly.
///
/// ```compile_fail,E0603
/// use nekooffice_migration::fresh_root::validate_created_observation;
/// ```
pub fn validate_created_outcome(
    binding: &FreshRootBinding,
    request: &FreshRootRequest,
    outcome: &FreshRootCreateOutcome,
) -> Result<FreshRootReceipt, FreshRootValidationError> {
    match outcome {
        FreshRootCreateOutcome::CreatedConfirmed(observation) => {
            validate_created_observation(binding, request, observation)
        }
        _ => Err(FreshRootValidationError::NotCreatedConfirmed),
    }
}

/// Only an `Observed` outcome reaches observed-observation validation.
pub fn validate_observed_outcome(
    binding: &FreshRootObservationBinding,
    request: &FreshRootRequest,
    outcome: &FreshRootObserveOutcome,
) -> Result<ObservedEmptySnapshot, FreshRootValidationError> {
    match outcome {
        FreshRootObserveOutcome::Observed(observation) => {
            validate_observed_observation(binding, request, observation)
        }
        FreshRootObserveOutcome::Indeterminate => Err(FreshRootValidationError::NotObserved),
    }
}
