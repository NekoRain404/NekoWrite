//! NKO-129/118/119 minimal authorized root hand-off binding.
//!
//! A binding only re-proves a complete, unique three-role preflight snapshot
//! for one of the two narrow root modes and derives the fixed target and
//! expected `.nekooffice-root` bytes. It carries no file descriptor and grants
//! no OS authority; the platform transaction independently enforces every
//! filesystem invariant.

use std::ffi::OsStr;
use std::fmt;

use crate::fresh_root::{FreshRootError, FreshRootObservationBinding, RootRecord};
use crate::preflight::{MIGRATION_MARKER_ID, Preflight, PreflightSummary};
use crate::{CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootUseMode {
    CreateFresh,
    VerifyExisting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifiedRootBindingError {
    NotCheckedAbsent,
    NotCheckedNewExisting,
    OutcomeCount,
    OutcomeOrderMismatch,
    OutcomeRoleMismatch,
    OutcomeStatusMismatch,
    ZeroGeneration,
    ZeroEpoch,
    InvalidPaths(FreshRootError),
    TargetDerivationFailed,
}

impl fmt::Display for VerifiedRootBindingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for VerifiedRootBindingError {}

/// Checked snapshot binding for one root mode; only the two named constructors
/// can derive it from complete preflight facts.
///
/// ```compile_fail
/// use nekooffice_migration::verified_root::VerifiedRootBinding;
/// let _ = VerifiedRootBinding { mode: todo!(), observation: todo!(), generation: 1, epoch: 1 };
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct VerifiedRootBinding {
    mode: RootUseMode,
    observation: FreshRootObservationBinding,
    generation: u64,
    epoch: u64,
}

impl fmt::Debug for VerifiedRootBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "VerifiedRootBinding(target_len={}, record_len={})",
            self.observation.target_raw().as_encoded_bytes().len(),
            self.observation.request().record_bytes().len()
        )
    }
}

impl VerifiedRootBinding {
    pub fn from_checked_absent(
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        epoch: u64,
    ) -> Result<Self, VerifiedRootBindingError> {
        Self::build(
            RootUseMode::CreateFresh,
            preflight,
            outcomes,
            generation,
            epoch,
            PreflightSummary::CheckedTargetsAbsent,
        )
    }

    pub fn from_checked_new_existing(
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        epoch: u64,
    ) -> Result<Self, VerifiedRootBindingError> {
        Self::build(
            RootUseMode::VerifyExisting,
            preflight,
            outcomes,
            generation,
            epoch,
            PreflightSummary::NewLocationNeedsVerification,
        )
    }

    fn build(
        mode: RootUseMode,
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        epoch: u64,
        expected_summary: PreflightSummary,
    ) -> Result<Self, VerifiedRootBindingError> {
        let targets = preflight.targets();
        if outcomes.len() != 3 || targets.len() != 3 {
            return Err(VerifiedRootBindingError::OutcomeCount);
        }
        // Re-prove the fixed role order before trusting any summary; a summary
        // match is not enough to accept a malformed collection.
        for (index, target) in targets.iter().enumerate() {
            if outcomes[index].id != target.id {
                return Err(if outcomes.iter().any(|outcome| outcome.id == target.id) {
                    VerifiedRootBindingError::OutcomeOrderMismatch
                } else {
                    VerifiedRootBindingError::OutcomeRoleMismatch
                });
            }
        }
        if preflight.summary(outcomes) != expected_summary {
            return Err(match mode {
                RootUseMode::CreateFresh => VerifiedRootBindingError::NotCheckedAbsent,
                RootUseMode::VerifyExisting => VerifiedRootBindingError::NotCheckedNewExisting,
            });
        }
        if generation == 0 {
            return Err(VerifiedRootBindingError::ZeroGeneration);
        }
        if epoch == 0 {
            return Err(VerifiedRootBindingError::ZeroEpoch);
        }
        for (outcome, target) in outcomes.iter().zip(&targets) {
            let expected_status = match mode {
                RootUseMode::CreateFresh => CandidateStatus::Absent,
                RootUseMode::VerifyExisting if target.id == NEKOFFICE_CANDIDATE_ID => {
                    CandidateStatus::PresentUnverified
                }
                RootUseMode::VerifyExisting
                    if matches!(target.id, LEGACY_CANDIDATE_ID | MIGRATION_MARKER_ID) =>
                {
                    CandidateStatus::Absent
                }
                RootUseMode::VerifyExisting => {
                    return Err(VerifiedRootBindingError::OutcomeRoleMismatch);
                }
            };
            if !same_status(&outcome.status, &expected_status) {
                return Err(VerifiedRootBindingError::OutcomeStatusMismatch);
            }
        }
        let observation =
            FreshRootObservationBinding::from_preflight(preflight).map_err(map_path_error)?;
        let target = observation.target_raw();
        let record = RootRecord::fresh_empty(target.as_encoded_bytes())
            .map_err(|_| VerifiedRootBindingError::TargetDerivationFailed)?;
        if observation.request().target_path().as_encoded_bytes() != target.as_encoded_bytes()
            || observation.request().record_bytes() != record.encode().as_slice()
        {
            return Err(VerifiedRootBindingError::TargetDerivationFailed);
        }
        Ok(Self {
            mode,
            observation,
            generation,
            epoch,
        })
    }

    pub fn mode(&self) -> RootUseMode {
        self.mode
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn request(&self) -> &crate::fresh_root::FreshRootRequest {
        self.observation.request()
    }

    pub fn target_raw(&self) -> &OsStr {
        self.observation.target_raw()
    }

    pub fn targets_raw(&self) -> [&OsStr; 3] {
        self.observation.targets_raw()
    }
}

fn same_status(actual: &CandidateStatus, expected: &CandidateStatus) -> bool {
    matches!(
        (actual, expected),
        (CandidateStatus::Absent, CandidateStatus::Absent)
            | (
                CandidateStatus::PresentUnverified,
                CandidateStatus::PresentUnverified
            )
    )
}

fn map_path_error(error: crate::fresh_root::FreshRootBindingError) -> VerifiedRootBindingError {
    use crate::fresh_root::FreshRootBindingError as Fresh;
    match error {
        Fresh::InvalidPaths(error) => VerifiedRootBindingError::InvalidPaths(error),
        Fresh::TargetDerivationFailed
        | Fresh::NotCheckedAbsent
        | Fresh::ZeroGeneration
        | Fresh::ZeroEpoch
        | Fresh::UnsupportedSchema
        | Fresh::EmptyTextVersion
        | Fresh::TextVersionTooLong => VerifiedRootBindingError::TargetDerivationFailed,
    }
}
