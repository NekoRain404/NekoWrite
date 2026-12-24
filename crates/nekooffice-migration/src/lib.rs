//! NKO-129 read-only startup discovery and NKO-118 preflight and intent receipts.
//!
//! `StartupPlan` supplies two ordered candidate locations; `discover_read_only`
//! probes exactly the targets injected by its caller. `Preflight` independently
//! appends the pending marker for existence-only probing; its content is undefined.
//! The persisted-intent slice drives an injected create-only commit port for a
//! private fixture record, never the existing marker. No data root is selected
//! or verified, and no copying, migration or root switching is authorized here.
//! Filesystem access remains entirely inside injected ports. The fresh-root
//! protocol slice validates a bounded private record against a checked-absent
//! binding and returns only a limited structural receipt, never a verified
//! root, global owner or service authorization. The legacy-inventory slice
//! binds a complete unique legacy-only check to a bounded read-only request and
//! re-validates listings into escaped presentation data without reading file
//! contents, verifying the root or authorizing migration. The migration-intent
//! slice encodes one confirmed pending intent record from a checked legacy-only
//! binding and drives the shared create-only commit state machine through an
//! injected marker slot port; it creates no root, copies nothing and grants no
//! migration authority. The reconciliation slice re-proves a checked pending
//! marker snapshot and performs one read-only marker inspection to classify
//! the recorded intent against the current candidate paths; it never writes,
//! deletes, retries, verifies a root or authorizes migration.

#![forbid(unsafe_code)]

pub mod fresh_root;
pub mod legacy_inventory;
pub mod migration_intent;
pub mod persisted_intent;
pub mod preflight;
pub mod reconciliation;
pub mod verified_root;

pub use legacy_inventory::{
    LegacyInventoryBinding, LegacyInventoryBindingError, LegacyInventorySummary,
    LegacyInventorySummaryEntry, LegacyInventorySummaryError, LegacyInventoryTypeCounts,
    ROOT_INVENTORY_MAX_ENTRIES, ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES,
    ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES, RootInventoryEntry, RootInventoryEntryError,
    RootInventoryEntryKind, RootInventoryFailure, RootInventoryListing, RootInventoryListingError,
    RootInventoryName, RootInventoryNameError, RootInventoryPort, RootInventoryRequest,
    RootInventorySizeTotal, RootInventoryTruncation, escape_inventory_display,
};
pub use migration_intent::{
    AttemptId, CancelFlag, MIGRATION_INTENT_CONFIRMATION_VERSION, MIGRATION_INTENT_VERSION,
    MIGRATION_MARKER_LEAF, MIGRATION_MARKER_MAX_FILE_BYTES, MarkerFileBytes, MarkerFileBytesError,
    MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
    MarkerSlotRequestError, MigrationIntentBinding, MigrationIntentBindingError,
    MigrationIntentOutcome, MigrationIntentRecord, MigrationIntentRecordError,
    record_migration_intent,
};
pub use preflight::{Preflight, PreflightSummary};
pub use reconciliation::{
    MigrationReviewOutcome, PendingMigrationBinding, PendingMigrationBindingError,
    RecordedIntentSummary, inspect_pending_migration,
};
pub use verified_root::{RootUseMode, VerifiedRootBinding, VerifiedRootBindingError};

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};

pub use nekooffice_storage::root_probe::{
    CandidateRoot, CandidateRootError, RootPresence, RootProbe, RootProbeError, escape_os_str,
};

pub const XDG_DATA_HOME_ENV: &str = "XDG_DATA_HOME";
pub const HOME_ENV: &str = "HOME";
pub const NEKOFFICE_CANDIDATE_ID: &str = "nekooffice";
pub const LEGACY_CANDIDATE_ID: &str = "dev.nekowite.app";
pub const NEKOFFICE_CANDIDATE_LABEL: &str = "NekoOffice data location (XDG_DATA_HOME/nekooffice)";
pub const LEGACY_CANDIDATE_LABEL: &str =
    "Legacy NekoOffice data location (XDG_DATA_HOME/dev.nekowite.app)";

/// Environment values read once by the composition boundary and injected here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartupEnvironment {
    pub xdg_data_home: Option<OsString>,
    pub home: Option<OsString>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupWarning {
    RelativeXdgDataHomeIgnored { path: OsString },
}

impl StartupWarning {
    /// Presentation text; raw path bytes are escaped only here.
    pub fn message(&self) -> String {
        match self {
            Self::RelativeXdgDataHomeIgnored { path } => format!(
                "Ignored relative XDG_DATA_HOME ({}); using HOME/.local/share.",
                escape_os_str(path)
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigurationSubject {
    XdgDataHome,
    Home,
}

impl ConfigurationSubject {
    pub fn name(self) -> &'static str {
        match self {
            Self::XdgDataHome => XDG_DATA_HOME_ENV,
            Self::Home => HOME_ENV,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigurationFailureReason {
    Missing,
    Empty,
    Relative,
    InvalidPath(CandidateRootError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationFailure {
    pub subject: ConfigurationSubject,
    pub path: Option<OsString>,
    pub reason: ConfigurationFailureReason,
}

impl ConfigurationFailure {
    pub fn message(&self) -> String {
        let name = self.subject.name();
        match self.reason {
            ConfigurationFailureReason::Missing => format!("{name} is not set"),
            ConfigurationFailureReason::Empty => format!("{name} is empty"),
            ConfigurationFailureReason::Relative => format!("{name} is not an absolute path"),
            ConfigurationFailureReason::InvalidPath(error) => {
                format!("{name} does not form a valid absolute candidate path: {error}")
            }
        }
    }

    /// Presentation path; raw bytes are escaped only here.
    pub fn display_path(&self) -> String {
        match &self.path {
            Some(path) => escape_os_str(path),
            None => self.subject.name().to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveryCandidate {
    pub id: &'static str,
    pub label: &'static str,
    pub root: CandidateRoot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupPlan {
    pub candidates: Vec<DiscoveryCandidate>,
    pub warnings: Vec<StartupWarning>,
    pub configuration_failure: Option<ConfigurationFailure>,
}

impl StartupPlan {
    pub fn empty() -> Self {
        Self {
            candidates: Vec::new(),
            warnings: Vec::new(),
            configuration_failure: None,
        }
    }

    pub fn probe_targets(&self) -> Vec<ProbeTarget> {
        self.candidates
            .iter()
            .map(|candidate| ProbeTarget {
                id: candidate.id,
                root: candidate.root.clone(),
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeTarget {
    pub id: &'static str,
    pub root: CandidateRoot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CandidateStatus {
    Absent,
    PresentUnverified,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CandidateOutcome {
    pub id: &'static str,
    pub status: CandidateStatus,
}

const CANDIDATE_SPECS: [(&str, &str, &str); 2] = [
    (
        NEKOFFICE_CANDIDATE_ID,
        NEKOFFICE_CANDIDATE_LABEL,
        NEKOFFICE_CANDIDATE_ID,
    ),
    (
        LEGACY_CANDIDATE_ID,
        LEGACY_CANDIDATE_LABEL,
        LEGACY_CANDIDATE_ID,
    ),
];

fn is_absolute_os(value: &OsStr) -> bool {
    value.as_bytes().first() == Some(&b'/')
}

fn append_raw_component(base: &OsStr, component: &str) -> OsString {
    let mut bytes = base.as_bytes().to_vec();
    if !bytes.ends_with(b"/") {
        bytes.push(b'/');
    }
    bytes.extend_from_slice(component.as_bytes());
    OsString::from_vec(bytes)
}

fn failed_plan(warnings: Vec<StartupWarning>, failure: ConfigurationFailure) -> StartupPlan {
    StartupPlan {
        candidates: Vec::new(),
        warnings,
        configuration_failure: Some(failure),
    }
}

fn home_fallback(home: Option<OsString>) -> Result<OsString, ConfigurationFailure> {
    match home {
        None => Err(ConfigurationFailure {
            subject: ConfigurationSubject::Home,
            path: None,
            reason: ConfigurationFailureReason::Missing,
        }),
        Some(home) if home.is_empty() => Err(ConfigurationFailure {
            subject: ConfigurationSubject::Home,
            path: Some(home),
            reason: ConfigurationFailureReason::Empty,
        }),
        Some(home) if !is_absolute_os(&home) => Err(ConfigurationFailure {
            subject: ConfigurationSubject::Home,
            path: Some(home),
            reason: ConfigurationFailureReason::Relative,
        }),
        Some(home) => Ok(append_raw_component(&home, ".local/share")),
    }
}

fn build_candidate_plan(
    subject: ConfigurationSubject,
    base: OsString,
    warnings: Vec<StartupWarning>,
) -> StartupPlan {
    let mut candidates = Vec::with_capacity(CANDIDATE_SPECS.len());
    for (id, label, directory) in CANDIDATE_SPECS {
        let raw = append_raw_component(&base, directory);
        match CandidateRoot::new(raw.clone()) {
            Ok(root) => candidates.push(DiscoveryCandidate { id, label, root }),
            Err(error) => {
                return failed_plan(
                    warnings,
                    ConfigurationFailure {
                        subject,
                        path: Some(raw),
                        reason: ConfigurationFailureReason::InvalidPath(error),
                    },
                );
            }
        }
    }
    StartupPlan {
        candidates,
        warnings,
        configuration_failure: None,
    }
}

/// Turn the injected environment into the ordered read-only candidate plan.
///
/// Relative `XDG_DATA_HOME` is ignored with a visible warning and falls back
/// to `HOME/.local/share`; there is no current-directory fallback. A missing
/// or relative fallback or any base that cannot form a valid absolute
/// candidate becomes a failed configuration row instead of being normalized.
pub fn plan_from_environment(environment: StartupEnvironment) -> StartupPlan {
    let mut warnings = Vec::new();
    let (subject, base) = match environment.xdg_data_home {
        Some(xdg) if !xdg.is_empty() => {
            if is_absolute_os(&xdg) {
                (ConfigurationSubject::XdgDataHome, xdg)
            } else {
                warnings.push(StartupWarning::RelativeXdgDataHomeIgnored { path: xdg });
                match home_fallback(environment.home) {
                    Ok(base) => (ConfigurationSubject::Home, base),
                    Err(failure) => return failed_plan(warnings, failure),
                }
            }
        }
        _ => match home_fallback(environment.home) {
            Ok(base) => (ConfigurationSubject::Home, base),
            Err(failure) => return failed_plan(warnings, failure),
        },
    };
    build_candidate_plan(subject, base, warnings)
}

/// Map one read-only probe of each target, preserving order. Probe errors are
/// explicit `failed` outcomes and are never mapped to `absent`.
pub fn discover_read_only(targets: &[ProbeTarget], probe: &dyn RootProbe) -> Vec<CandidateOutcome> {
    targets
        .iter()
        .map(|target| {
            let status = match probe.probe(&target.root) {
                Ok(RootPresence::Absent) => CandidateStatus::Absent,
                Ok(RootPresence::PresentUnverified) => CandidateStatus::PresentUnverified,
                Err(error) => CandidateStatus::Failed(error.to_string()),
            };
            CandidateOutcome {
                id: target.id,
                status,
            }
        })
        .collect()
}
