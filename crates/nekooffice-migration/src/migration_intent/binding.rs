//! Checked legacy-only binding for one pending migration intent record.
//!
//! `MigrationIntentBinding` re-proves the complete unique three-target check
//! in fixed role order, derives the legacy source, proposed target and marker
//! paths from their shared raw parent, and binds the snapshot generation and
//! epoch. It grants no root verification, selection or migration authority.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use nekooffice_storage::migration_marker::{MarkerSlotRequest, MarkerSlotRequestError};

use crate::persisted_intent::IntentBinding;
use crate::preflight::{MIGRATION_MARKER_ID, Preflight, PreflightSummary};
use crate::{
    CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID, ProbeTarget,
};

use super::codec::{MigrationIntentRecord, validate_intent_path};
use super::{
    MIGRATION_INTENT_CONFIRMATION_VERSION, MIGRATION_INTENT_VERSION, MIGRATION_MARKER_LEAF,
};

const ROLES: [&str; 3] = [
    NEKOFFICE_CANDIDATE_ID,
    LEGACY_CANDIDATE_ID,
    MIGRATION_MARKER_ID,
];
const LEAVES: [&[u8]; 3] = [
    b"nekooffice",
    b"dev.nekowite.app",
    MIGRATION_MARKER_LEAF.as_bytes(),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationIntentBindingError {
    NotCheckedLegacyOnly,
    ZeroGeneration,
    ZeroEpoch,
    TargetDerivationFailed,
    InvalidSlotBase(MarkerSlotRequestError),
}

impl fmt::Display for MigrationIntentBindingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for MigrationIntentBindingError {}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct DerivedPaths {
    pub(crate) source: OsString,
    pub(crate) target: OsString,
    pub(crate) marker: OsString,
    pub(crate) slot_request: MarkerSlotRequest,
}

fn split_parent_leaf(raw: &[u8]) -> Option<(Vec<u8>, &[u8])> {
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
    Some((parent, leaf))
}

fn join_raw(base: &OsStr, leaf: &[u8]) -> Vec<u8> {
    let mut bytes = base.as_bytes().to_vec();
    if !bytes.ends_with(b"/") {
        bytes.push(b'/');
    }
    bytes.extend_from_slice(leaf);
    bytes
}

pub(crate) fn derive_paths(
    targets: &[ProbeTarget],
) -> Result<DerivedPaths, MigrationIntentBindingError> {
    if targets.len() != ROLES.len() {
        return Err(MigrationIntentBindingError::TargetDerivationFailed);
    }
    for (target, role) in targets.iter().zip(ROLES.iter()) {
        if target.id != *role {
            return Err(MigrationIntentBindingError::TargetDerivationFailed);
        }
    }
    let mut base: Option<Vec<u8>> = None;
    let mut raws: [&[u8]; 3] = [&[]; 3];
    for (index, (target, expected_leaf)) in targets.iter().zip(LEAVES.iter()).enumerate() {
        let bytes = target.root.as_os_str().as_bytes();
        let (parent, leaf) =
            split_parent_leaf(bytes).ok_or(MigrationIntentBindingError::TargetDerivationFailed)?;
        if leaf != *expected_leaf {
            return Err(MigrationIntentBindingError::TargetDerivationFailed);
        }
        match &base {
            Some(existing) if existing.as_slice() != parent.as_slice() => {
                return Err(MigrationIntentBindingError::TargetDerivationFailed);
            }
            Some(_) => {}
            None => base = Some(parent),
        }
        raws[index] = bytes;
    }
    let base = base.ok_or(MigrationIntentBindingError::TargetDerivationFailed)?;
    let slot_request = MarkerSlotRequest::new(OsString::from_vec(base))
        .map_err(MigrationIntentBindingError::InvalidSlotBase)?;
    // Source is the legacy root and target is the proposed new root; both must
    // have the stricter record path shape, and rejoining base and leaf must
    // reproduce the exact checked bytes.
    let source_raw = raws[1];
    let target_raw = raws[0];
    let marker_raw = raws[2];
    if !validate_intent_path(source_raw)
        || !validate_intent_path(target_raw)
        || !validate_intent_path(marker_raw)
    {
        return Err(MigrationIntentBindingError::TargetDerivationFailed);
    }
    if join_raw(slot_request.base(), LEAVES[1]) != source_raw
        || join_raw(slot_request.base(), LEAVES[0]) != target_raw
        || join_raw(slot_request.base(), LEAVES[2]) != marker_raw
    {
        return Err(MigrationIntentBindingError::TargetDerivationFailed);
    }
    Ok(DerivedPaths {
        source: OsString::from_vec(source_raw.to_vec()),
        target: OsString::from_vec(target_raw.to_vec()),
        marker: OsString::from_vec(marker_raw.to_vec()),
        slot_request,
    })
}

/// Checked binding for one complete unique legacy-only snapshot. The struct is
/// not constructible outside this module and never converts into a verified
/// root or migration authorization:
///
/// ```compile_fail,E0451
/// use nekooffice_migration::migration_intent::MigrationIntentBinding;
/// fn forge() -> MigrationIntentBinding {
///     MigrationIntentBinding {
///         source: todo!(),
///         target: todo!(),
///         marker: todo!(),
///         slot_request: todo!(),
///         generation: 1,
///         epoch: 1,
///     }
/// }
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct MigrationIntentBinding {
    source: OsString,
    target: OsString,
    marker: OsString,
    slot_request: MarkerSlotRequest,
    generation: u64,
    epoch: u64,
}

impl fmt::Debug for MigrationIntentBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "MigrationIntentBinding(generation={}, epoch={}, source_len={}, target_len={}, marker_len={}, base_len={})",
            self.generation,
            self.epoch,
            self.source.as_bytes().len(),
            self.target.as_bytes().len(),
            self.marker.as_bytes().len(),
            self.slot_request.base().as_bytes().len(),
        )
    }
}

impl MigrationIntentBinding {
    /// Re-prove the complete unique legacy-only check in fixed role order
    /// `[nekooffice Absent, dev.nekowite.app PresentUnverified,
    /// nekooffice.migration Absent]` before deriving any path or accepting the
    /// snapshot generation and epoch.
    pub fn from_checked_legacy(
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        epoch: u64,
    ) -> Result<Self, MigrationIntentBindingError> {
        if preflight.summary(outcomes) != PreflightSummary::LegacyLocationNeedsMigrationReview {
            return Err(MigrationIntentBindingError::NotCheckedLegacyOnly);
        }
        if outcomes.len() != ROLES.len() {
            return Err(MigrationIntentBindingError::NotCheckedLegacyOnly);
        }
        // The summary check is order-insensitive, so re-prove exact role order
        // and per-role status instead of trusting only the summary enum.
        let expected = [
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
        ];
        for ((outcome, role), status) in outcomes.iter().zip(ROLES.iter()).zip(expected.iter()) {
            if outcome.id != *role || outcome.status != *status {
                return Err(MigrationIntentBindingError::NotCheckedLegacyOnly);
            }
        }
        if generation == 0 {
            return Err(MigrationIntentBindingError::ZeroGeneration);
        }
        if epoch == 0 {
            return Err(MigrationIntentBindingError::ZeroEpoch);
        }
        let derived = derive_paths(&preflight.targets())?;
        Ok(Self {
            source: derived.source,
            target: derived.target,
            marker: derived.marker,
            slot_request: derived.slot_request,
            generation,
            epoch,
        })
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn source_raw(&self) -> &OsStr {
        &self.source
    }

    pub fn target_raw(&self) -> &OsStr {
        &self.target
    }

    pub fn marker_raw(&self) -> &OsStr {
        &self.marker
    }

    pub fn slot_base(&self) -> &OsStr {
        self.slot_request.base()
    }

    pub fn slot_request(&self) -> &MarkerSlotRequest {
        &self.slot_request
    }

    /// Encode the pending migration intent record for this confirmed binding.
    pub fn record_bytes(&self) -> Vec<u8> {
        MigrationIntentRecord::from_validated_parts(
            self.source.as_bytes(),
            self.target.as_bytes(),
            MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes(),
        )
        .encode()
    }

    /// Reconstruct the shared `IntentBinding` shape for byte comparison with a
    /// decoded record, using the fixed intent version constant.
    pub fn intent_binding(&self) -> IntentBinding {
        IntentBinding::new(
            self.source.as_bytes(),
            self.target.as_bytes(),
            MIGRATION_INTENT_VERSION.as_bytes(),
            MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes(),
        )
        .expect("validated migration intent binding fields fit intent bounds")
    }

    /// True only when the decoded record re-encodes to the same four shared
    /// binding fields as this snapshot.
    pub fn matches_record(&self, record: &MigrationIntentRecord) -> bool {
        record
            .to_intent_binding()
            .is_ok_and(|intent| intent == self.intent_binding())
    }

    /// Replace the invalidation epoch after the caller advances it (Confirm
    /// pattern); zero is refused so stale checks stay distinguishable.
    pub fn with_invalidation_epoch(
        mut self,
        epoch: u64,
    ) -> Result<Self, MigrationIntentBindingError> {
        if epoch == 0 {
            return Err(MigrationIntentBindingError::ZeroEpoch);
        }
        self.epoch = epoch;
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CandidateRoot;

    fn target(id: &'static str, raw: &str) -> ProbeTarget {
        ProbeTarget {
            id,
            root: CandidateRoot::new(raw).expect("valid fixture root"),
        }
    }

    #[test]
    fn derivation_refuses_wrong_order_parent_and_leaf_shapes() {
        let valid = [
            target(NEKOFFICE_CANDIDATE_ID, "/base/nekooffice"),
            target(LEGACY_CANDIDATE_ID, "/base/dev.nekowite.app"),
            target(MIGRATION_MARKER_ID, "/base/nekooffice.migration"),
        ];
        let derived = derive_paths(&valid).expect("valid derivation");
        assert_eq!(derived.source.as_bytes(), b"/base/dev.nekowite.app");
        assert_eq!(derived.target.as_bytes(), b"/base/nekooffice");
        assert_eq!(derived.marker.as_bytes(), b"/base/nekooffice.migration");

        let reordered = [valid[1].clone(), valid[0].clone(), valid[2].clone()];
        assert_eq!(
            derive_paths(&reordered).err(),
            Some(MigrationIntentBindingError::TargetDerivationFailed)
        );
        let wrong_parent = [
            target(NEKOFFICE_CANDIDATE_ID, "/one/nekooffice"),
            target(LEGACY_CANDIDATE_ID, "/two/dev.nekowite.app"),
            target(MIGRATION_MARKER_ID, "/one/nekooffice.migration"),
        ];
        assert_eq!(
            derive_paths(&wrong_parent).err(),
            Some(MigrationIntentBindingError::TargetDerivationFailed)
        );
        let wrong_leaf = [
            target(NEKOFFICE_CANDIDATE_ID, "/base/other"),
            target(LEGACY_CANDIDATE_ID, "/base/dev.nekowite.app"),
            target(MIGRATION_MARKER_ID, "/base/nekooffice.migration"),
        ];
        assert_eq!(
            derive_paths(&wrong_leaf).err(),
            Some(MigrationIntentBindingError::TargetDerivationFailed)
        );
        let bad_base = [
            target(NEKOFFICE_CANDIDATE_ID, "/base/nekooffice"),
            target(LEGACY_CANDIDATE_ID, "/base/dev.nekowite.app"),
        ];
        assert_eq!(
            derive_paths(&bad_base).err(),
            Some(MigrationIntentBindingError::TargetDerivationFailed)
        );
    }
}
