//! NKO-118 read-only migration preflight.
//!
//! `Preflight` validates the existing two-candidate [`StartupPlan`] and derives
//! the pending-migration intent marker at `$XDG_DATA_HOME/nekooffice.migration`
//! from the candidates' common raw parent. Only target existence is ever
//! probed through the injected [`RootProbe`](crate::RootProbe): this module
//! does not read marker contents, create or write anything, authorize
//! migration, or treat absent checked entries as a global no-data conclusion.

use std::ffi::OsString;
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use crate::{
    CANDIDATE_SPECS, CandidateOutcome, CandidateRoot, CandidateRootError, CandidateStatus,
    ProbeTarget, StartupPlan, append_raw_component,
};

/// Fixed role ID for the pending-migration intent marker target.
pub const MIGRATION_MARKER_ID: &str = "nekooffice.migration";
pub const MIGRATION_MARKER_LABEL: &str =
    "Pending migration intent marker (XDG_DATA_HOME/nekooffice.migration)";

/// The marker entry is a sibling of the two candidate roots under their
/// shared `$XDG_DATA_HOME` base and never one of the candidate roots.
const MIGRATION_MARKER_NAME: &str = "nekooffice.migration";

const TARGET_COUNT: usize = CANDIDATE_SPECS.len() + 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreflightError {
    ConfigurationFailed,
    UnexpectedCandidate { id: &'static str },
    DuplicateCandidate { id: &'static str },
    MissingCandidate { id: &'static str },
    CandidateOrderMismatch,
    CandidateRootMismatch { id: &'static str },
    InvalidMarkerRoot(CandidateRootError),
}

impl fmt::Display for PreflightError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConfigurationFailed => {
                formatter.write_str("startup data location configuration failed")
            }
            Self::UnexpectedCandidate { id } => {
                write!(formatter, "unexpected data location candidate `{id}`")
            }
            Self::DuplicateCandidate { id } => {
                write!(formatter, "duplicate data location candidate `{id}`")
            }
            Self::MissingCandidate { id } => {
                write!(formatter, "missing data location candidate `{id}`")
            }
            Self::CandidateOrderMismatch => {
                formatter.write_str("data location candidates are out of order")
            }
            Self::CandidateRootMismatch { id } => write!(
                formatter,
                "data location candidate `{id}` root does not match the shared base"
            ),
            Self::InvalidMarkerRoot(error) => {
                write!(
                    formatter,
                    "migration intent marker path is invalid: {error}"
                )
            }
        }
    }
}

impl std::error::Error for PreflightError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreflightSummary {
    /// Outcome collection is malformed or any probe failed; never downgraded
    /// to absent or to a marker-present conclusion.
    Indeterminate,
    /// The pending-migration marker exists (existence only); reconcile before
    /// any new migration or write.
    ReconciliationRequired,
    /// New and legacy roots both exist; inspect the conflict before writing.
    ConflictCheckRequired,
    /// Only the new root exists; verify it before treating it as usable.
    NewLocationNeedsVerification,
    /// Only the legacy root exists; review migration impact.
    LegacyLocationNeedsMigrationReview,
    /// None of the three checked targets were found. This is not a global
    /// no-data statement about other locations.
    CheckedTargetsAbsent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preflight {
    targets: [ProbeTarget; TARGET_COUNT],
}

impl Preflight {
    /// Validate the plan's two roles and derive the marker from their common
    /// raw parent. No canonicalization, lossy conversion, filesystem or cwd
    /// access happens here.
    pub fn from_plan(plan: &StartupPlan) -> Result<Self, PreflightError> {
        if plan.configuration_failure.is_some() {
            return Err(PreflightError::ConfigurationFailed);
        }
        for candidate in &plan.candidates {
            if !CANDIDATE_SPECS.iter().any(|(id, _, _)| *id == candidate.id) {
                return Err(PreflightError::UnexpectedCandidate { id: candidate.id });
            }
        }
        for (id, _, _) in CANDIDATE_SPECS {
            let count = plan
                .candidates
                .iter()
                .filter(|candidate| candidate.id == id)
                .count();
            if count > 1 {
                return Err(PreflightError::DuplicateCandidate { id });
            }
        }
        for (id, _, _) in CANDIDATE_SPECS {
            let present = plan.candidates.iter().any(|candidate| candidate.id == id);
            if !present {
                return Err(PreflightError::MissingCandidate { id });
            }
        }
        if plan.candidates.len() != CANDIDATE_SPECS.len()
            || CANDIDATE_SPECS
                .iter()
                .zip(plan.candidates.iter())
                .any(|((id, _, _), candidate)| *id != candidate.id)
        {
            return Err(PreflightError::CandidateOrderMismatch);
        }

        let mut shared_parent: Option<Vec<u8>> = None;
        for (spec, candidate) in CANDIDATE_SPECS.iter().zip(plan.candidates.iter()) {
            let (id, _, directory) = *spec;
            let (parent, leaf) = raw_parent_and_leaf(&candidate.root)
                .ok_or(PreflightError::CandidateRootMismatch { id })?;
            if leaf != directory.as_bytes() {
                return Err(PreflightError::CandidateRootMismatch { id });
            }
            match &shared_parent {
                None => shared_parent = Some(parent),
                Some(existing) if existing.as_slice() != parent.as_slice() => {
                    return Err(PreflightError::CandidateRootMismatch { id });
                }
                Some(_) => {}
            }
        }
        let Some(parent) = shared_parent else {
            return Err(PreflightError::MissingCandidate {
                id: CANDIDATE_SPECS[0].0,
            });
        };
        // The parent bytes come from validated candidates; append the marker
        // leaf raw so a `/` base still yields `/nekooffice.migration`.
        let parent_raw = OsString::from_vec(parent);
        let marker_raw = append_raw_component(&parent_raw, MIGRATION_MARKER_NAME);
        let marker_root =
            CandidateRoot::new(marker_raw).map_err(PreflightError::InvalidMarkerRoot)?;

        // Explicit fixed role array: if CANDIDATE_SPECS grows, TARGET_COUNT
        // changes and this initializer fails to compile instead of silently
        // dropping a role.
        let targets: [ProbeTarget; TARGET_COUNT] = [
            ProbeTarget {
                id: CANDIDATE_SPECS[0].0,
                root: plan.candidates[0].root.clone(),
            },
            ProbeTarget {
                id: CANDIDATE_SPECS[1].0,
                root: plan.candidates[1].root.clone(),
            },
            ProbeTarget {
                id: MIGRATION_MARKER_ID,
                root: marker_root,
            },
        ];
        Ok(Self { targets })
    }

    /// Fixed probe targets: the two original candidate roots in plan order,
    /// then the independent marker target, each exactly once.
    pub fn targets(&self) -> Vec<ProbeTarget> {
        self.targets.to_vec()
    }

    /// Pure classification of a complete, unique outcome set for these three
    /// roles. Malformed collections and any failed probe are indeterminate
    /// before marker presence is considered.
    pub fn summary(&self, outcomes: &[CandidateOutcome]) -> PreflightSummary {
        let mut new_status = None;
        let mut legacy_status = None;
        let mut marker_status = None;
        for outcome in outcomes {
            let slot = if outcome.id == self.targets[0].id {
                &mut new_status
            } else if outcome.id == self.targets[1].id {
                &mut legacy_status
            } else if outcome.id == self.targets[2].id {
                &mut marker_status
            } else {
                return PreflightSummary::Indeterminate;
            };
            if slot.is_some() {
                return PreflightSummary::Indeterminate;
            }
            *slot = Some(&outcome.status);
        }
        let (Some(new_status), Some(legacy_status), Some(marker_status)) =
            (new_status, legacy_status, marker_status)
        else {
            return PreflightSummary::Indeterminate;
        };
        if is_failed(new_status) || is_failed(legacy_status) || is_failed(marker_status) {
            return PreflightSummary::Indeterminate;
        }
        if matches!(marker_status, CandidateStatus::PresentUnverified) {
            return PreflightSummary::ReconciliationRequired;
        }
        match (new_status, legacy_status) {
            (CandidateStatus::PresentUnverified, CandidateStatus::PresentUnverified) => {
                PreflightSummary::ConflictCheckRequired
            }
            (CandidateStatus::PresentUnverified, CandidateStatus::Absent) => {
                PreflightSummary::NewLocationNeedsVerification
            }
            (CandidateStatus::Absent, CandidateStatus::PresentUnverified) => {
                PreflightSummary::LegacyLocationNeedsMigrationReview
            }
            (CandidateStatus::Absent, CandidateStatus::Absent) => {
                PreflightSummary::CheckedTargetsAbsent
            }
            _ => PreflightSummary::Indeterminate,
        }
    }
}

fn is_failed(status: &CandidateStatus) -> bool {
    matches!(status, CandidateStatus::Failed(_))
}

fn raw_parent_and_leaf(root: &CandidateRoot) -> Option<(Vec<u8>, &[u8])> {
    let bytes = root.as_os_str().as_bytes();
    let slash = bytes.iter().rposition(|byte| *byte == b'/')?;
    let leaf = &bytes[slash + 1..];
    if leaf.is_empty() {
        return None;
    }
    let parent = if slash == 0 {
        b"/".to_vec()
    } else {
        bytes[..slash].to_vec()
    };
    Some((parent, leaf))
}
