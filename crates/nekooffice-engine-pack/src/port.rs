//! Discovery and resource-probe ports plus scoped cancellation and outcomes.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::compat::Incompatibility;
use crate::digest::Sha256Digest;
use crate::id::{EngineId, ResourceId};
use crate::manifest::{EnginePackManifest, ManifestBytes, ManifestDecodeError};

/// Cooperative atomic cancellation flag. A cancel observed at a gate wins over
/// that stage's failure; a cancel after `Valid` is returned is not retroactive.
#[derive(Clone, Debug, Default)]
pub struct CancelFlag {
    cancelled: Arc<AtomicBool>,
}

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// Opaque marker for a port instance bound by its adapter to one immutable
/// package root or staged/trial scope. The crate never carries a path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackScope(());

impl PackScope {
    pub const fn new() -> Self {
        Self(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveryRequest {
    engine: EngineId,
}

impl DiscoveryRequest {
    pub fn new(engine: EngineId) -> Self {
        Self { engine }
    }

    pub fn engine(&self) -> &EngineId {
        &self.engine
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceProbeRequest {
    engine: EngineId,
    resource: crate::manifest::ResourceEntry,
}

impl ResourceProbeRequest {
    pub fn new(engine: EngineId, resource: crate::manifest::ResourceEntry) -> Self {
        Self { engine, resource }
    }

    pub fn engine(&self) -> &EngineId {
        &self.engine
    }

    pub fn resource(&self) -> &crate::manifest::ResourceEntry {
        &self.resource
    }
}

/// Synchronous discovery port. Implementations bind one immutable package root
/// at construction and must not read process globals or environment state.
pub trait EnginePackDiscoveryPort: Send + Sync {
    fn discover(&self, request: &DiscoveryRequest, cancel: &CancelFlag) -> DiscoveryOutcome;
}

/// Synchronous resource probe port bound to the same immutable scope.
pub trait EnginePackResourceProbePort: Send + Sync {
    fn probe(&self, request: &ResourceProbeRequest, cancel: &CancelFlag) -> ResourceProbeOutcome;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscoveryOutcome {
    Found(ManifestBytes),
    Missing,
    Unreadable,
    TooLarge { limit: usize },
    Cancelled,
}

impl fmt::Display for DiscoveryOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Found(bytes) => write!(f, "manifest discovered ({} bytes)", bytes.len()),
            Self::Missing => f.write_str("manifest missing"),
            Self::Unreadable => f.write_str("manifest unreadable"),
            Self::TooLarge { limit } => write!(f, "manifest too large (limit {limit})"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceProbeOutcome {
    Match,
    Missing,
    Unreadable,
    Rejected,
    SizeMismatch { actual: u64 },
    DigestMismatch { actual: Sha256Digest },
    Cancelled,
}

impl fmt::Display for ResourceProbeOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Match => f.write_str("resource match"),
            Self::Missing => f.write_str("resource missing"),
            Self::Unreadable => f.write_str("resource unreadable"),
            Self::Rejected => f.write_str("resource rejected"),
            Self::SizeMismatch { actual } => write!(f, "resource size mismatch: actual {actual}"),
            Self::DigestMismatch { actual } => {
                write!(f, "resource digest mismatch: actual {actual}")
            }
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceValidationFailure {
    Missing {
        engine: EngineId,
        resource: ResourceId,
    },
    Unreadable {
        engine: EngineId,
        resource: ResourceId,
    },
    Rejected {
        engine: EngineId,
        resource: ResourceId,
    },
    SizeMismatch {
        engine: EngineId,
        resource: ResourceId,
        expected: u64,
        actual: u64,
    },
    DigestMismatch {
        engine: EngineId,
        resource: ResourceId,
        expected: Sha256Digest,
        actual: Sha256Digest,
    },
}

impl fmt::Display for ResourceValidationFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing { engine, resource } => {
                write!(f, "resource missing: engine {engine}, resource {resource}")
            }
            Self::Unreadable { engine, resource } => {
                write!(
                    f,
                    "resource unreadable: engine {engine}, resource {resource}"
                )
            }
            Self::Rejected { engine, resource } => {
                write!(f, "resource rejected: engine {engine}, resource {resource}")
            }
            Self::SizeMismatch {
                engine,
                resource,
                expected,
                actual,
            } => write!(
                f,
                "resource size mismatch: engine {engine}, resource {resource}, expected {expected}, actual {actual}"
            ),
            Self::DigestMismatch {
                engine,
                resource,
                expected,
                actual,
            } => write!(
                f,
                "resource digest mismatch: engine {engine}, resource {resource}, expected {expected}, actual {actual}"
            ),
        }
    }
}

impl std::error::Error for ResourceValidationFailure {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceValidationOutcome {
    Valid,
    Invalid(ResourceValidationFailure),
    Cancelled,
}

impl fmt::Display for ResourceValidationOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Valid => f.write_str("resources valid"),
            Self::Invalid(failure) => write!(f, "resources invalid: {failure}"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackCheckOutcome {
    Valid(EnginePackManifest),
    DiscoveryMissing,
    DiscoveryUnreadable,
    DiscoveryTooLarge { limit: usize },
    ManifestInvalid(ManifestDecodeError),
    Incompatible(Incompatibility),
    ResourcesInvalid(ResourceValidationFailure),
    Cancelled,
}

impl fmt::Display for PackCheckOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Valid(manifest) => write!(
                f,
                "pack valid: engine {}, build {}",
                manifest.engine(),
                manifest.build_id()
            ),
            Self::DiscoveryMissing => f.write_str("manifest discovery missing"),
            Self::DiscoveryUnreadable => f.write_str("manifest discovery unreadable"),
            Self::DiscoveryTooLarge { limit } => {
                write!(f, "manifest discovery too large (limit {limit})")
            }
            Self::ManifestInvalid(error) => write!(f, "manifest invalid: {error}"),
            Self::Incompatible(error) => write!(f, "manifest incompatible: {error}"),
            Self::ResourcesInvalid(failure) => write!(f, "pack resources invalid: {failure}"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ResourceValidationFailure;

    #[test]
    fn resource_validation_failure_implements_error() {
        fn assert_error<E: std::error::Error>() {}
        assert_error::<ResourceValidationFailure>();
    }
}
