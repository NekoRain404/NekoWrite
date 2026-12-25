//! Explicit compatibility query and two-pass comparison.

use std::collections::HashSet;
use std::fmt;

use crate::id::{AbiId, AbiVersion, CapabilityId, EngineId, TargetId};
use crate::limits::{MAX_ABI_CONTRACTS, MAX_CAPABILITIES};
use crate::manifest::{AbiContract, EnginePackManifest, ManifestDecodeError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompatibilityQuery {
    engine: EngineId,
    target: TargetId,
    abi: Vec<AbiContract>,
    required_capabilities: Vec<CapabilityId>,
}

impl CompatibilityQuery {
    pub fn new(
        engine: EngineId,
        target: TargetId,
        abi: Vec<AbiContract>,
        required_capabilities: Vec<CapabilityId>,
    ) -> Result<Self, QueryError> {
        validate_abi(&abi)?;
        validate_capabilities(&required_capabilities)?;
        Ok(Self {
            engine,
            target,
            abi,
            required_capabilities,
        })
    }

    pub fn engine(&self) -> &EngineId {
        &self.engine
    }

    pub fn target(&self) -> &TargetId {
        &self.target
    }

    pub fn abi(&self) -> &[AbiContract] {
        &self.abi
    }

    pub fn required_capabilities(&self) -> &[CapabilityId] {
        &self.required_capabilities
    }
}

fn validate_abi(abi: &[AbiContract]) -> Result<(), QueryError> {
    if abi.is_empty() {
        return Err(QueryError::NoAbiContract);
    }
    if abi.len() > MAX_ABI_CONTRACTS {
        return Err(QueryError::TooManyAbiContracts {
            actual: abi.len(),
            limit: MAX_ABI_CONTRACTS,
        });
    }
    let mut seen = HashSet::with_capacity(abi.len());
    for contract in abi {
        if !seen.insert(contract.id().as_str()) {
            return Err(QueryError::DuplicateAbi {
                id: contract.id().clone(),
            });
        }
    }
    for pair in abi.windows(2) {
        if pair[0].id() > pair[1].id() {
            return Err(QueryError::UnsortedAbi {
                previous: pair[0].id().clone(),
                next: pair[1].id().clone(),
            });
        }
    }
    Ok(())
}

fn validate_capabilities(capabilities: &[CapabilityId]) -> Result<(), QueryError> {
    if capabilities.len() > MAX_CAPABILITIES {
        return Err(QueryError::TooManyCapabilities {
            actual: capabilities.len(),
            limit: MAX_CAPABILITIES,
        });
    }
    let mut seen = HashSet::with_capacity(capabilities.len());
    for capability in capabilities {
        if !seen.insert(capability.as_str()) {
            return Err(QueryError::DuplicateCapability {
                id: capability.clone(),
            });
        }
    }
    for pair in capabilities.windows(2) {
        if pair[0] > pair[1] {
            return Err(QueryError::UnsortedCapability {
                previous: pair[0].clone(),
                next: pair[1].clone(),
            });
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    NoAbiContract,
    TooManyAbiContracts {
        actual: usize,
        limit: usize,
    },
    DuplicateAbi {
        id: AbiId,
    },
    UnsortedAbi {
        previous: AbiId,
        next: AbiId,
    },
    TooManyCapabilities {
        actual: usize,
        limit: usize,
    },
    DuplicateCapability {
        id: CapabilityId,
    },
    UnsortedCapability {
        previous: CapabilityId,
        next: CapabilityId,
    },
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAbiContract => f.write_str("query requires at least one ABI contract"),
            Self::TooManyAbiContracts { actual, limit } => {
                write!(f, "too many query ABI contracts: {actual} (limit {limit})")
            }
            Self::DuplicateAbi { id } => write!(f, "duplicate query ABI contract: {id}"),
            Self::UnsortedAbi { previous, next } => {
                write!(
                    f,
                    "query ABI contracts not strictly ascending: {previous} before {next}"
                )
            }
            Self::TooManyCapabilities { actual, limit } => {
                write!(f, "too many query capabilities: {actual} (limit {limit})")
            }
            Self::DuplicateCapability { id } => {
                write!(f, "duplicate query capability: {id}")
            }
            Self::UnsortedCapability { previous, next } => {
                write!(
                    f,
                    "query capabilities not strictly ascending: {previous} before {next}"
                )
            }
        }
    }
}

impl std::error::Error for QueryError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Incompatibility {
    EngineMismatch {
        expected: EngineId,
        found: EngineId,
    },
    TargetMismatch {
        expected: TargetId,
        found: TargetId,
    },
    AbiMissing {
        required: AbiId,
    },
    AbiVersionMismatch {
        abi: AbiId,
        expected: AbiVersion,
        found: AbiVersion,
    },
    CapabilityMissing {
        required: CapabilityId,
    },
}

impl fmt::Display for Incompatibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EngineMismatch { expected, found } => {
                write!(f, "engine mismatch: expected {expected}, found {found}")
            }
            Self::TargetMismatch { expected, found } => {
                write!(f, "target mismatch: expected {expected}, found {found}")
            }
            Self::AbiMissing { required } => {
                write!(f, "required ABI contract missing: {required}")
            }
            Self::AbiVersionMismatch {
                abi,
                expected,
                found,
            } => write!(
                f,
                "ABI {abi} version mismatch: expected {expected}, found {found}"
            ),
            Self::CapabilityMissing { required } => {
                write!(f, "required capability missing: {required}")
            }
        }
    }
}

impl std::error::Error for Incompatibility {}

pub fn check_compatibility(
    manifest: &EnginePackManifest,
    query: &CompatibilityQuery,
) -> Result<(), Incompatibility> {
    if manifest.engine() != query.engine() {
        return Err(Incompatibility::EngineMismatch {
            expected: query.engine().clone(),
            found: manifest.engine().clone(),
        });
    }
    if manifest.target() != query.target() {
        return Err(Incompatibility::TargetMismatch {
            expected: query.target().clone(),
            found: manifest.target().clone(),
        });
    }
    for required in query.abi() {
        if !manifest
            .abi()
            .iter()
            .any(|found| found.id() == required.id())
        {
            return Err(Incompatibility::AbiMissing {
                required: required.id().clone(),
            });
        }
    }
    for required in query.abi() {
        if let Some(found) = manifest
            .abi()
            .iter()
            .find(|contract| contract.id() == required.id())
            && found.version() != required.version()
        {
            return Err(Incompatibility::AbiVersionMismatch {
                abi: required.id().clone(),
                expected: required.version(),
                found: found.version(),
            });
        }
    }
    for required in query.required_capabilities() {
        if !manifest
            .capabilities()
            .iter()
            .any(|capability| capability == required)
        {
            return Err(Incompatibility::CapabilityMissing {
                required: required.clone(),
            });
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolveError {
    Decode(ManifestDecodeError),
    Incompatible(Incompatibility),
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(error) => write!(f, "manifest decode failed: {error}"),
            Self::Incompatible(error) => write!(f, "manifest incompatible: {error}"),
        }
    }
}

impl std::error::Error for ResolveError {}

pub fn resolve_compatible(
    bytes: &[u8],
    query: &CompatibilityQuery,
) -> Result<EnginePackManifest, ResolveError> {
    let manifest = EnginePackManifest::decode(bytes).map_err(ResolveError::Decode)?;
    check_compatibility(&manifest, query).map_err(ResolveError::Incompatible)?;
    Ok(manifest)
}
