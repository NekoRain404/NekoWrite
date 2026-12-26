//! Pure engine startup models, outcomes and immutable snapshots.

use std::fmt;
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::sync::Arc;

use nekooffice_engine_pack::{
    BuildId, CompatibilityQuery, EngineId, Incompatibility, ManifestDecodeError, QueryError,
    ResourcePath, ResourceValidationFailure, VersionToken,
};
use nekooffice_localization::MessageId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EngineStartupGeneration(NonZeroU64);

impl EngineStartupGeneration {
    pub(crate) fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Self)
    }

    pub fn get(self) -> u64 {
        self.0.get()
    }

    pub fn next(self) -> Option<Self> {
        self.get().checked_add(1).and_then(Self::new)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineStartupTargetError {
    QueryEngineMismatch {
        engine: EngineId,
        query_engine: EngineId,
    },
}

impl fmt::Display for EngineStartupTargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QueryEngineMismatch {
                engine,
                query_engine,
            } => write!(
                f,
                "engine startup query targets engine {query_engine}, not {engine}"
            ),
        }
    }
}

impl std::error::Error for EngineStartupTargetError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineStartupTarget {
    engine: EngineId,
    manifest: ResourcePath,
    label: MessageId,
    query: CompatibilityQuery,
}

impl EngineStartupTarget {
    pub fn new(
        engine: EngineId,
        manifest: ResourcePath,
        label: MessageId,
        query: CompatibilityQuery,
    ) -> Result<Self, EngineStartupTargetError> {
        if query.engine() != &engine {
            return Err(EngineStartupTargetError::QueryEngineMismatch {
                engine,
                query_engine: query.engine().clone(),
            });
        }
        Ok(Self {
            engine,
            manifest,
            label,
            query,
        })
    }

    pub fn engine(&self) -> &EngineId {
        &self.engine
    }

    pub fn manifest(&self) -> &ResourcePath {
        &self.manifest
    }

    pub fn label(&self) -> MessageId {
        self.label
    }

    pub fn query(&self) -> &CompatibilityQuery {
        &self.query
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineStartupPlanError {
    NoTargets,
    DuplicateEngine { engine: EngineId },
    Target(EngineStartupTargetError),
    Query(QueryError),
}

impl fmt::Display for EngineStartupPlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTargets => f.write_str("engine startup plan requires at least one target"),
            Self::DuplicateEngine { engine } => {
                write!(f, "duplicate engine startup target for engine {engine}")
            }
            Self::Target(error) => write!(f, "{error}"),
            Self::Query(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for EngineStartupPlanError {}

impl From<EngineStartupTargetError> for EngineStartupPlanError {
    fn from(error: EngineStartupTargetError) -> Self {
        Self::Target(error)
    }
}

impl From<QueryError> for EngineStartupPlanError {
    fn from(error: QueryError) -> Self {
        Self::Query(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineRootFailure {
    InvalidRoot,
    NoManifests,
    DuplicateEngine,
    Missing,
    NotDirectory,
    UnsafePath,
    PermissionDenied,
    Unsupported,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineStartupFailure {
    Root(EngineRootFailure),
    DiscoveryMissing,
    DiscoveryUnreadable,
    DiscoveryTooLarge { limit: usize },
    ManifestInvalid(ManifestDecodeError),
    Incompatible(Incompatibility),
    ResourcesInvalid(ResourceValidationFailure),
    Stopped,
    Exhausted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineCheckOutcome {
    Valid {
        version: VersionToken,
        build_id: BuildId,
    },
    Cancelled,
    Failed(EngineStartupFailure),
}

pub trait EngineStartupCheckRun: Send + Sync {
    fn check(
        &self,
        target: &EngineStartupTarget,
        cancel: &nekooffice_engine_pack::CancelFlag,
    ) -> EngineCheckOutcome;
}

pub trait EngineStartupChecker: Send + Sync {
    fn begin_run(&self) -> Arc<dyn EngineStartupCheckRun>;
}

pub struct EngineStartupPlan {
    checker: Arc<dyn EngineStartupChecker>,
    targets: Vec<EngineStartupTarget>,
}

impl EngineStartupPlan {
    pub fn with_checker(
        checker: Arc<dyn EngineStartupChecker>,
        targets: Vec<EngineStartupTarget>,
    ) -> Result<Self, EngineStartupPlanError> {
        if targets.is_empty() {
            return Err(EngineStartupPlanError::NoTargets);
        }
        let mut seen: Vec<&EngineId> = Vec::with_capacity(targets.len());
        for target in &targets {
            if seen.contains(&target.engine()) {
                return Err(EngineStartupPlanError::DuplicateEngine {
                    engine: target.engine().clone(),
                });
            }
            seen.push(target.engine());
        }
        Ok(Self { checker, targets })
    }

    #[cfg(target_os = "linux")]
    pub fn from_package_root(
        pack_root: Option<PathBuf>,
        targets: Vec<EngineStartupTarget>,
    ) -> Result<Self, EngineStartupPlanError> {
        let checker =
            super::linux_checker::LinuxEngineStartupChecker::from_targets(pack_root, &targets);
        Self::with_checker(Arc::new(checker), targets)
    }

    pub fn targets(&self) -> &[EngineStartupTarget] {
        &self.targets
    }

    pub fn begin_run(&self) -> Arc<dyn EngineStartupCheckRun> {
        self.checker.begin_run()
    }
}

impl fmt::Debug for EngineStartupPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let engines: Vec<&str> = self.targets.iter().map(|t| t.engine().as_str()).collect();
        f.debug_struct("EngineStartupPlan")
            .field("target_count", &self.targets.len())
            .field("engines", &engines)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineStartupSnapshot {
    generation: Option<EngineStartupGeneration>,
    root_ready: bool,
    entries: Vec<EngineStartupEntry>,
}

impl EngineStartupSnapshot {
    pub(crate) fn new(
        generation: Option<EngineStartupGeneration>,
        root_ready: bool,
        entries: Vec<EngineStartupEntry>,
    ) -> Self {
        Self {
            generation,
            root_ready,
            entries,
        }
    }

    pub fn entries(&self) -> &[EngineStartupEntry] {
        &self.entries
    }

    pub fn generation(&self) -> Option<EngineStartupGeneration> {
        self.generation
    }

    pub fn root_ready(&self) -> bool {
        self.root_ready
    }

    pub fn is_checking(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| matches!(entry.status, EnginePackStatus::Checking { .. }))
    }

    pub fn capability_for(&self, engine: &EngineId) -> EngineCapabilityState {
        self.entries
            .iter()
            .find(|entry| entry.engine() == engine)
            .map(EngineStartupEntry::capability)
            .unwrap_or(EngineCapabilityState::Disabled(
                EngineDisabledReason::Unconfigured,
            ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineStartupEntry {
    engine: EngineId,
    label: MessageId,
    status: EnginePackStatus,
}

impl EngineStartupEntry {
    pub(crate) fn new(engine: EngineId, label: MessageId, status: EnginePackStatus) -> Self {
        Self {
            engine,
            label,
            status,
        }
    }

    pub fn engine(&self) -> &EngineId {
        &self.engine
    }

    pub fn label(&self) -> MessageId {
        self.label
    }

    pub fn status(&self) -> &EnginePackStatus {
        &self.status
    }

    pub fn capability(&self) -> EngineCapabilityState {
        let reason = match &self.status {
            EnginePackStatus::WaitingForDataRoot => EngineDisabledReason::WaitingForDataRoot,
            EnginePackStatus::Checking { .. } => EngineDisabledReason::Checking,
            EnginePackStatus::Valid { .. } => EngineDisabledReason::HandshakeUnavailable,
            EnginePackStatus::Cancelled { .. } => EngineDisabledReason::Cancelled,
            EnginePackStatus::Failed { failure, .. } => match failure {
                EngineStartupFailure::Stopped | EngineStartupFailure::Exhausted => {
                    EngineDisabledReason::CheckStopped
                }
                _ => EngineDisabledReason::PackInvalid,
            },
        };
        EngineCapabilityState::Disabled(reason)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnginePackStatus {
    WaitingForDataRoot,
    Checking {
        generation: EngineStartupGeneration,
    },
    Valid {
        generation: EngineStartupGeneration,
        version: VersionToken,
        build_id: BuildId,
    },
    Failed {
        generation: Option<EngineStartupGeneration>,
        failure: EngineStartupFailure,
    },
    Cancelled {
        generation: EngineStartupGeneration,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineCapabilityState {
    Disabled(EngineDisabledReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineDisabledReason {
    Unconfigured,
    WaitingForDataRoot,
    Checking,
    PackInvalid,
    CheckStopped,
    Cancelled,
    HandshakeUnavailable,
}
