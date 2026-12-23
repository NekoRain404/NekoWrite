//! NKO-118/129 read-only review of a pending migration intent marker.
//!
//! [`PendingMigrationBinding`] re-proves the three-target pending-marker check
//! and derives only the marker slot request and the current raw candidate
//! paths. [`inspect_pending_migration`] calls the injected [`MarkerSlotPort`]
//! once for a bounded read-only inspection and maps the result into a finite
//! [`MigrationReviewOutcome`]. Nothing here writes, deletes, fsyncs, retries,
//! creates or verifies a root, migrates data or produces a persisted intent or
//! reconciliation ticket.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::OsStrExt;

use crate::legacy_inventory::escape_inventory_display;
use crate::migration_intent::binding::derive_paths;
use crate::migration_intent::{
    MIGRATION_INTENT_CONFIRMATION_VERSION, MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort,
    MarkerSlotRequest, MarkerSlotRequestError, MigrationIntentBindingError, MigrationIntentRecord,
};
use crate::preflight::{MIGRATION_MARKER_ID, Preflight, PreflightSummary};
use crate::{
    CandidateOutcome, CandidateRoot, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID,
    ProbeTarget,
};

const ROLES: [&str; 3] = [
    NEKOFFICE_CANDIDATE_ID,
    LEGACY_CANDIDATE_ID,
    MIGRATION_MARKER_ID,
];

/// Fixed record format line shown for a decoded pending migration intent.
const RECORDED_FORMAT: &str = "pending_migration_intent schema 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingMigrationBindingError {
    NotCheckedPending,
    ZeroGeneration,
    ZeroEpoch,
    TargetDerivationFailed,
    InvalidSlotBase(MarkerSlotRequestError),
}

impl fmt::Display for PendingMigrationBindingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for PendingMigrationBindingError {}

/// Private to this module and never convertable into a verified root, merge,
/// migration or root selection capability. Fields stay private:
///
/// ```compile_fail,E0451
/// use nekooffice_migration::reconciliation::PendingMigrationBinding;
/// fn forge() -> PendingMigrationBinding {
///     PendingMigrationBinding {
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
pub struct PendingMigrationBinding {
    source: OsString,
    target: OsString,
    marker: OsString,
    slot_request: MarkerSlotRequest,
    generation: u64,
    epoch: u64,
}

impl fmt::Debug for PendingMigrationBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "PendingMigrationBinding(generation={}, epoch={}, source_len={}, target_len={}, marker_len={}, base_len={})",
            self.generation,
            self.epoch,
            self.source.as_bytes().len(),
            self.target.as_bytes().len(),
            self.marker.as_bytes().len(),
            self.slot_request.base().as_bytes().len(),
        )
    }
}

fn map_derivation_error(error: MigrationIntentBindingError) -> PendingMigrationBindingError {
    match error {
        MigrationIntentBindingError::TargetDerivationFailed => {
            PendingMigrationBindingError::TargetDerivationFailed
        }
        MigrationIntentBindingError::InvalidSlotBase(failure) => {
            PendingMigrationBindingError::InvalidSlotBase(failure)
        }
        MigrationIntentBindingError::NotCheckedLegacyOnly
        | MigrationIntentBindingError::ZeroGeneration
        | MigrationIntentBindingError::ZeroEpoch => {
            PendingMigrationBindingError::TargetDerivationFailed
        }
    }
}

impl PendingMigrationBinding {
    /// Re-prove `Preflight::summary == ReconciliationRequired`, the fixed role
    /// order `[nekooffice, dev.nekowite.app, nekooffice.migration]`, a
    /// `PresentUnverified` marker, `Absent|PresentUnverified` new and legacy
    /// roots, nonzero generation/epoch and one shared raw parent with fixed
    /// leaves before accepting any path or snapshot stamp.
    pub fn from_checked_pending(
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        epoch: u64,
    ) -> Result<Self, PendingMigrationBindingError> {
        if preflight.summary(outcomes) != PreflightSummary::ReconciliationRequired {
            return Err(PendingMigrationBindingError::NotCheckedPending);
        }
        if outcomes.len() != ROLES.len() {
            return Err(PendingMigrationBindingError::NotCheckedPending);
        }
        // The summary is order-insensitive, so re-prove role order and the
        // per-role status set instead of trusting the summary enum alone.
        for (index, outcome) in outcomes.iter().enumerate() {
            if outcome.id != ROLES[index] {
                return Err(PendingMigrationBindingError::NotCheckedPending);
            }
            let accepted = match index {
                0 | 1 => matches!(
                    outcome.status,
                    CandidateStatus::Absent | CandidateStatus::PresentUnverified
                ),
                _ => outcome.status == CandidateStatus::PresentUnverified,
            };
            if !accepted {
                return Err(PendingMigrationBindingError::NotCheckedPending);
            }
        }
        if generation == 0 {
            return Err(PendingMigrationBindingError::ZeroGeneration);
        }
        if epoch == 0 {
            return Err(PendingMigrationBindingError::ZeroEpoch);
        }
        let derived = derive_paths(&preflight.targets()).map_err(map_derivation_error)?;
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

    pub fn slot_request(&self) -> &MarkerSlotRequest {
        &self.slot_request
    }

    /// Replace the invalidation epoch after the caller advances it; zero is
    /// refused so a stale check stays distinguishable.
    pub fn with_invalidation_epoch(
        mut self,
        epoch: u64,
    ) -> Result<Self, PendingMigrationBindingError> {
        if epoch == 0 {
            return Err(PendingMigrationBindingError::ZeroEpoch);
        }
        self.epoch = epoch;
        Ok(self)
    }
}

/// Bounded escaped presentation of one decoded pending migration intent
/// record. Raw bytes are never stored; Debug prints only lengths and field
/// names, never the escaped paths or raw bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct RecordedIntentSummary {
    source_display: String,
    target_display: String,
    format: &'static str,
    confirmation_version: &'static str,
}

impl fmt::Debug for RecordedIntentSummary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RecordedIntentSummary")
            .field("source_display_len", &self.source_display.len())
            .field("target_display_len", &self.target_display.len())
            .field("format", &self.format)
            .field("confirmation_version", &self.confirmation_version)
            .finish()
    }
}

impl RecordedIntentSummary {
    fn from_record(record: &MigrationIntentRecord) -> Self {
        Self {
            source_display: escape_inventory_display(OsStr::from_bytes(record.source())),
            target_display: escape_inventory_display(OsStr::from_bytes(record.target())),
            format: RECORDED_FORMAT,
            confirmation_version: MIGRATION_INTENT_CONFIRMATION_VERSION,
        }
    }

    pub fn source_display(&self) -> &str {
        &self.source_display
    }

    pub fn target_display(&self) -> &str {
        &self.target_display
    }

    pub fn format(&self) -> &'static str {
        self.format
    }

    pub fn confirmation_version(&self) -> &'static str {
        self.confirmation_version
    }
}

/// Explicit read-only review outcomes. No variant carries a write, retry,
/// verified-root or migration authorization capability.
#[derive(Clone, PartialEq, Eq)]
pub enum MigrationReviewOutcome {
    MatchesCurrent(RecordedIntentSummary),
    Different(RecordedIntentSummary),
    InvalidRecord,
    MarkerAbsent,
    SlotBaseMissing,
    SlotBaseNotDirectory,
    SlotUnsafePath,
    SlotNotRegular,
    SlotOversized,
    SlotPermissionDenied,
    SlotUnsupported,
    SlotUnavailable,
    Malformed,
}

impl fmt::Debug for MigrationReviewOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MatchesCurrent(summary) => formatter
                .debug_tuple("MatchesCurrent")
                .field(summary)
                .finish(),
            Self::Different(summary) => formatter.debug_tuple("Different").field(summary).finish(),
            Self::InvalidRecord => formatter.write_str("InvalidRecord"),
            Self::MarkerAbsent => formatter.write_str("MarkerAbsent"),
            Self::SlotBaseMissing => formatter.write_str("SlotBaseMissing"),
            Self::SlotBaseNotDirectory => formatter.write_str("SlotBaseNotDirectory"),
            Self::SlotUnsafePath => formatter.write_str("SlotUnsafePath"),
            Self::SlotNotRegular => formatter.write_str("SlotNotRegular"),
            Self::SlotOversized => formatter.write_str("SlotOversized"),
            Self::SlotPermissionDenied => formatter.write_str("SlotPermissionDenied"),
            Self::SlotUnsupported => formatter.write_str("SlotUnsupported"),
            Self::SlotUnavailable => formatter.write_str("SlotUnavailable"),
            Self::Malformed => formatter.write_str("Malformed"),
        }
    }
}

impl MigrationReviewOutcome {
    /// Every review outcome is strictly read-only; this never implies any
    /// migration or verification authority.
    pub fn is_read_only(&self) -> bool {
        true
    }
}

fn slot_failure_outcome(failure: MarkerSlotFailure) -> MigrationReviewOutcome {
    match failure {
        MarkerSlotFailure::BaseMissing => MigrationReviewOutcome::SlotBaseMissing,
        MarkerSlotFailure::BaseNotDirectory => MigrationReviewOutcome::SlotBaseNotDirectory,
        MarkerSlotFailure::UnsafePath => MigrationReviewOutcome::SlotUnsafePath,
        MarkerSlotFailure::NotRegular => MigrationReviewOutcome::SlotNotRegular,
        MarkerSlotFailure::Oversized => MigrationReviewOutcome::SlotOversized,
        MarkerSlotFailure::PermissionDenied => MigrationReviewOutcome::SlotPermissionDenied,
        MarkerSlotFailure::Unsupported => MigrationReviewOutcome::SlotUnsupported,
        MarkerSlotFailure::Unavailable => MigrationReviewOutcome::SlotUnavailable,
    }
}

// Re-derive from the binding's own private fields so a broken private
// invariant fails closed as `Malformed` instead of reading a foreign slot.
fn binding_is_consistent(binding: &PendingMigrationBinding) -> bool {
    let Ok(target_root) = CandidateRoot::new(binding.target_raw().to_os_string()) else {
        return false;
    };
    let Ok(source_root) = CandidateRoot::new(binding.source_raw().to_os_string()) else {
        return false;
    };
    let Ok(marker_root) = CandidateRoot::new(binding.marker_raw().to_os_string()) else {
        return false;
    };
    let targets = [
        ProbeTarget {
            id: NEKOFFICE_CANDIDATE_ID,
            root: target_root,
        },
        ProbeTarget {
            id: LEGACY_CANDIDATE_ID,
            root: source_root,
        },
        ProbeTarget {
            id: MIGRATION_MARKER_ID,
            root: marker_root,
        },
    ];
    match derive_paths(&targets) {
        Ok(derived) => {
            derived.source.as_os_str() == binding.source.as_os_str()
                && derived.target.as_os_str() == binding.target.as_os_str()
                && derived.marker.as_os_str() == binding.marker.as_os_str()
                && derived.slot_request == binding.slot_request
        }
        Err(_) => false,
    }
}

/// Inspect the pending migration intent marker once, read-only.
///
/// Only `binding.slot_request()` is used and only `inspect` is called: no
/// commit port is bound, nothing is staged, published, synced, deleted or
/// retried, and no persisted-intent or reconciliation ticket is produced.
pub fn inspect_pending_migration(
    binding: &PendingMigrationBinding,
    port: &dyn MarkerSlotPort,
) -> MigrationReviewOutcome {
    if !binding_is_consistent(binding) {
        return MigrationReviewOutcome::Malformed;
    }
    match port.inspect(binding.slot_request()) {
        Ok(MarkerInspectOutcome::Absent) => MigrationReviewOutcome::MarkerAbsent,
        Ok(MarkerInspectOutcome::Present(bytes)) => {
            match MigrationIntentRecord::decode(bytes.bytes()) {
                Err(_) => MigrationReviewOutcome::InvalidRecord,
                Ok(record) => {
                    let summary = RecordedIntentSummary::from_record(&record);
                    let matches = record.source() == binding.source_raw().as_bytes()
                        && record.target() == binding.target_raw().as_bytes();
                    if matches {
                        MigrationReviewOutcome::MatchesCurrent(summary)
                    } else {
                        MigrationReviewOutcome::Different(summary)
                    }
                }
            }
        }
        Err(failure) => slot_failure_outcome(failure),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nekooffice_storage::CommitPort;

    struct PanicPort;

    impl MarkerSlotPort for PanicPort {
        fn bind_commit_port(
            &self,
            _request: &MarkerSlotRequest,
        ) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure> {
            panic!("malformed binding must not bind a commit port")
        }

        fn inspect(
            &self,
            _request: &MarkerSlotRequest,
        ) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
            panic!("malformed binding must not inspect")
        }
    }

    fn broken_binding() -> PendingMigrationBinding {
        // Swapped fixed leaves break the invariant a valid constructor proves.
        PendingMigrationBinding {
            source: OsString::from("/base/nekooffice"),
            target: OsString::from("/base/dev.nekowite.app"),
            marker: OsString::from("/base/nekooffice.migration"),
            slot_request: MarkerSlotRequest::new("/base").expect("valid base"),
            generation: 1,
            epoch: 1,
        }
    }

    #[test]
    fn broken_private_binding_invariant_returns_malformed_without_port_calls() {
        let binding = broken_binding();
        let outcome = inspect_pending_migration(&binding, &PanicPort);
        assert_eq!(outcome, MigrationReviewOutcome::Malformed);
        assert!(outcome.is_read_only());
        let debug = format!("{binding:?}");
        assert!(!debug.contains("/base"));
        assert!(!debug.contains("nekooffice."));
        assert!(!debug.contains("nekooffice\""));
    }

    #[test]
    fn derivation_maps_wrong_role_parent_and_leaf_to_target_derivation_failed() {
        let target = |id: &'static str, raw: &str| ProbeTarget {
            id,
            root: CandidateRoot::new(raw).expect("valid fixture root"),
        };
        let wrong_parent = [
            target(NEKOFFICE_CANDIDATE_ID, "/one/nekooffice"),
            target(LEGACY_CANDIDATE_ID, "/two/dev.nekowite.app"),
            target(MIGRATION_MARKER_ID, "/one/nekooffice.migration"),
        ];
        let wrong_leaf = [
            target(NEKOFFICE_CANDIDATE_ID, "/base/other"),
            target(LEGACY_CANDIDATE_ID, "/base/dev.nekowite.app"),
            target(MIGRATION_MARKER_ID, "/base/nekooffice.migration"),
        ];
        let reordered = [
            target(LEGACY_CANDIDATE_ID, "/base/dev.nekowite.app"),
            target(NEKOFFICE_CANDIDATE_ID, "/base/nekooffice"),
            target(MIGRATION_MARKER_ID, "/base/nekooffice.migration"),
        ];
        for targets in [&wrong_parent, &wrong_leaf, &reordered] {
            let error = derive_paths(targets).err().expect("derivation must fail");
            assert_eq!(
                map_derivation_error(error),
                PendingMigrationBindingError::TargetDerivationFailed
            );
        }
        let root_base = [
            target(NEKOFFICE_CANDIDATE_ID, "/nekooffice"),
            target(LEGACY_CANDIDATE_ID, "/dev.nekowite.app"),
            target(MIGRATION_MARKER_ID, "/nekooffice.migration"),
        ];
        let derived = derive_paths(&root_base).expect("root base derivation");
        assert_eq!(derived.slot_request.base().as_bytes(), b"/");
        assert_eq!(derived.source.as_bytes(), b"/dev.nekowite.app");
        assert_eq!(derived.target.as_bytes(), b"/nekooffice");
        assert_eq!(derived.marker.as_bytes(), b"/nekooffice.migration");
    }
}
