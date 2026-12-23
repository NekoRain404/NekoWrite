//! Binding types for the NKO-129 fresh root protocol.
//!
//! `FreshRootObservationBinding` derives fixed positions from a valid
//! `Preflight` and grants no creation authority. `FreshRootBinding` is produced
//! only from a complete unique three-absent check and adds generation, epoch,
//! schema and confirmation text version.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use crate::preflight::{MIGRATION_MARKER_ID, Preflight, PreflightSummary};
use crate::{CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID};

use super::codec::RootRecord;
use super::{FreshRootError, FreshRootRequest, ROOT_RECORD_SCHEMA_VERSION};

pub const MAX_TEXT_VERSION_BYTES: usize = 4096;

macro_rules! getters {
    (ref { $($name:ident() -> $ty:ty => $field:ident),* $(,)? }) => {
        $(pub fn $name(&self) -> $ty { &self.$field })*
    };
    ($($name:ident() -> $ty:ty => $field:ident),* $(,)?) => {
        $(pub fn $name(&self) -> $ty { self.$field })*
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshRootBindingError {
    NotCheckedAbsent,
    InvalidPaths(FreshRootError),
    ZeroGeneration,
    ZeroEpoch,
    UnsupportedSchema,
    EmptyTextVersion,
    TextVersionTooLong,
    TargetDerivationFailed,
}
impl fmt::Display for FreshRootBindingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}
impl std::error::Error for FreshRootBindingError {}

/// Read-only positions derived from a valid `Preflight`; no absent gate and
/// no creation authority, and it never converts into a creation binding.
///
/// ```compile_fail,E0308
/// use nekooffice_migration::fresh_root::{FreshRootBinding, FreshRootObservationBinding};
/// fn upgrade(binding: FreshRootObservationBinding) -> FreshRootBinding { binding }
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct FreshRootObservationBinding {
    request: FreshRootRequest,
    targets: [OsString; 3],
}
impl fmt::Debug for FreshRootObservationBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "FreshRootObservationBinding(target_len={})",
            self.targets[0].as_bytes().len()
        )
    }
}
impl FreshRootObservationBinding {
    pub fn from_preflight(preflight: &Preflight) -> Result<Self, FreshRootBindingError> {
        let targets = preflight.targets();
        if targets.len() != 3 {
            return Err(FreshRootBindingError::TargetDerivationFailed);
        }
        let roles = [
            NEKOFFICE_CANDIDATE_ID,
            LEGACY_CANDIDATE_ID,
            MIGRATION_MARKER_ID,
        ];
        let mut raw: [OsString; 3] = [OsString::new(), OsString::new(), OsString::new()];
        let mut base: Option<Vec<u8>> = None;
        let mut leaves: Vec<Vec<u8>> = Vec::with_capacity(3);
        for (index, role) in roles.iter().enumerate() {
            let found: Vec<_> = targets.iter().filter(|target| target.id == *role).collect();
            let [target] = found.as_slice() else {
                return Err(FreshRootBindingError::TargetDerivationFailed);
            };
            let bytes = target.root.as_os_str().as_bytes();
            let (parent, leaf) =
                split_parent_leaf(bytes).ok_or(FreshRootBindingError::TargetDerivationFailed)?;
            if leaf != role.as_bytes() {
                return Err(FreshRootBindingError::TargetDerivationFailed);
            }
            match &base {
                Some(existing) if existing != &parent => {
                    return Err(FreshRootBindingError::TargetDerivationFailed);
                }
                Some(_) => {}
                None => base = Some(parent),
            }
            raw[index] = OsString::from_vec(bytes.to_vec());
            leaves.push(leaf);
        }
        let base = base.ok_or(FreshRootBindingError::TargetDerivationFailed)?;
        let target = raw[0].as_bytes();
        let record = RootRecord::fresh_empty(target)
            .map_err(|_| FreshRootBindingError::TargetDerivationFailed)?;
        let request = FreshRootRequest::new(
            OsString::from_vec(base),
            OsString::from_vec(leaves[0].clone()),
            OsString::from_vec(leaves[1].clone()),
            OsString::from_vec(leaves[2].clone()),
            record.encode(),
        )
        .map_err(FreshRootBindingError::InvalidPaths)?;
        if request.target_path().as_bytes() != target {
            return Err(FreshRootBindingError::TargetDerivationFailed);
        }
        Ok(Self {
            request,
            targets: raw,
        })
    }
    pub fn request(&self) -> &FreshRootRequest {
        &self.request
    }
    pub fn target_raw(&self) -> &OsStr {
        &self.targets[0]
    }
    pub fn targets_raw(&self) -> [&OsStr; 3] {
        [&self.targets[0], &self.targets[1], &self.targets[2]]
    }
}

/// Creation confirmation binding; only `from_checked_absent` can construct it.
#[derive(Clone, PartialEq, Eq)]
pub struct FreshRootBinding {
    observation: FreshRootObservationBinding,
    generation: u64,
    epoch: u64,
    schema_version: u16,
    text_version: Vec<u8>,
}
impl fmt::Debug for FreshRootBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "FreshRootBinding(generation={}, epoch={}, schema={}, text_len={}, target_len={})",
            self.generation,
            self.epoch,
            self.schema_version,
            self.text_version.len(),
            self.observation.targets[0].as_bytes().len()
        )
    }
}
impl FreshRootBinding {
    pub fn from_checked_absent(
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        schema_version: u16,
        text_version: &str,
    ) -> Result<Self, FreshRootBindingError> {
        if preflight.summary(outcomes) != PreflightSummary::CheckedTargetsAbsent {
            return Err(FreshRootBindingError::NotCheckedAbsent);
        }
        // Re-prove complete unique absence instead of trusting only a summary
        // enum; any malformed collection is refused as not checked absent.
        let targets = preflight.targets();
        if outcomes.len() != 3 || targets.len() != 3 {
            return Err(FreshRootBindingError::NotCheckedAbsent);
        }
        for target in &targets {
            let mut matching = outcomes.iter().filter(|outcome| outcome.id == target.id);
            let Some(outcome) = matching.next() else {
                return Err(FreshRootBindingError::NotCheckedAbsent);
            };
            if !matches!(outcome.status, CandidateStatus::Absent) || matching.next().is_some() {
                return Err(FreshRootBindingError::NotCheckedAbsent);
            }
        }
        if generation == 0 {
            return Err(FreshRootBindingError::ZeroGeneration);
        }
        if schema_version != ROOT_RECORD_SCHEMA_VERSION {
            return Err(FreshRootBindingError::UnsupportedSchema);
        }
        if text_version.is_empty() {
            return Err(FreshRootBindingError::EmptyTextVersion);
        }
        if text_version.len() > MAX_TEXT_VERSION_BYTES {
            return Err(FreshRootBindingError::TextVersionTooLong);
        }
        let observation = FreshRootObservationBinding::from_preflight(preflight)?;
        Ok(Self {
            observation,
            generation,
            epoch: generation,
            schema_version,
            text_version: text_version.as_bytes().to_vec(),
        })
    }
    getters! {
        generation() -> u64 => generation, epoch() -> u64 => epoch,
        schema_version() -> u16 => schema_version
    }
    getters! { ref { text_version() -> &[u8] => text_version } }
    pub fn request(&self) -> &FreshRootRequest {
        self.observation.request()
    }
    pub fn target_raw(&self) -> &OsStr {
        self.observation.target_raw()
    }
    pub fn targets_raw(&self) -> [&OsStr; 3] {
        self.observation.targets_raw()
    }
    pub fn with_invalidation_epoch(mut self, epoch: u64) -> Result<Self, FreshRootBindingError> {
        if epoch == 0 {
            return Err(FreshRootBindingError::ZeroEpoch);
        }
        self.epoch = epoch;
        Ok(self)
    }
}

fn split_parent_leaf(raw: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let slash = raw.iter().rposition(|byte| *byte == b'/')?;
    let leaf = &raw[slash + 1..];
    if leaf.is_empty() {
        return None;
    }
    let parent = if slash == 0 {
        b"/".to_vec()
    } else {
        raw[..slash].to_vec()
    };
    Some((parent, leaf.to_vec()))
}
