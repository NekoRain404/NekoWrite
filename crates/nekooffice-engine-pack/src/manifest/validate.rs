//! Schema collection validation and error payloads.

use std::collections::HashSet;
use std::fmt;

use crate::limits::{MAX_ABI_CONTRACTS, MAX_CAPABILITIES, MAX_PATCHES, MAX_RESOURCES};

use super::{AbiContract, ManifestParts, ResourceEntry};
use crate::id::{AbiId, CapabilityId, PatchId, ResourceId};
use crate::path::ResourcePath;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    InvalidEngineId,
    InvalidVersionToken,
    InvalidBuildId,
    InvalidSourceCommit,
    InvalidBuildTime,
    InvalidPatchId,
    InvalidTargetId,
    InvalidAbiId,
    ZeroAbiVersion,
    InvalidCapabilityId,
    InvalidResourceId,
    InvalidResourceKind,
    InvalidResourcePath,
    InvalidResourceDigest,
    TooManyPatches {
        actual: usize,
        limit: usize,
    },
    DuplicatePatch {
        id: PatchId,
    },
    UnsortedPatch {
        previous: PatchId,
        next: PatchId,
    },
    TooManyAbiContracts {
        actual: usize,
        limit: usize,
    },
    NoAbiContract,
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
    TooManyResources {
        actual: usize,
        limit: usize,
    },
    NoResource,
    DuplicateResourceId {
        id: ResourceId,
    },
    DuplicateResourcePath {
        path: ResourcePath,
    },
    UnsortedResources {
        previous: ResourceId,
        next: ResourceId,
    },
    TooLargeEncoding {
        encoded_len: usize,
        limit: usize,
    },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEngineId => f.write_str("invalid engine id"),
            Self::InvalidVersionToken => f.write_str("invalid version token"),
            Self::InvalidBuildId => f.write_str("invalid build id"),
            Self::InvalidSourceCommit => f.write_str("invalid source commit"),
            Self::InvalidBuildTime => f.write_str("invalid build time"),
            Self::InvalidPatchId => f.write_str("invalid patch id"),
            Self::InvalidTargetId => f.write_str("invalid target id"),
            Self::InvalidAbiId => f.write_str("invalid ABI id"),
            Self::ZeroAbiVersion => f.write_str("ABI version must be non-zero"),
            Self::InvalidCapabilityId => f.write_str("invalid capability id"),
            Self::InvalidResourceId => f.write_str("invalid resource id"),
            Self::InvalidResourceKind => f.write_str("invalid resource kind"),
            Self::InvalidResourcePath => f.write_str("invalid resource path"),
            Self::InvalidResourceDigest => f.write_str("invalid resource digest"),
            Self::TooManyPatches { actual, limit } => {
                write!(f, "too many patches: {actual} (limit {limit})")
            }
            Self::DuplicatePatch { id } => write!(f, "duplicate patch id: {id}"),
            Self::UnsortedPatch { previous, next } => {
                write!(
                    f,
                    "patches not strictly ascending: {previous} before {next}"
                )
            }
            Self::TooManyAbiContracts { actual, limit } => {
                write!(f, "too many ABI contracts: {actual} (limit {limit})")
            }
            Self::NoAbiContract => f.write_str("at least one ABI contract is required"),
            Self::DuplicateAbi { id } => write!(f, "duplicate ABI contract: {id}"),
            Self::UnsortedAbi { previous, next } => {
                write!(
                    f,
                    "ABI contracts not strictly ascending: {previous} before {next}"
                )
            }
            Self::TooManyCapabilities { actual, limit } => {
                write!(f, "too many capabilities: {actual} (limit {limit})")
            }
            Self::DuplicateCapability { id } => write!(f, "duplicate capability id: {id}"),
            Self::UnsortedCapability { previous, next } => {
                write!(
                    f,
                    "capabilities not strictly ascending: {previous} before {next}"
                )
            }
            Self::TooManyResources { actual, limit } => {
                write!(f, "too many resources: {actual} (limit {limit})")
            }
            Self::NoResource => f.write_str("at least one resource entry is required"),
            Self::DuplicateResourceId { id } => write!(f, "duplicate resource id: {id}"),
            Self::DuplicateResourcePath { path } => {
                write!(f, "duplicate resource path: {path}")
            }
            Self::UnsortedResources { previous, next } => {
                write!(
                    f,
                    "resources not strictly ascending: {previous} before {next}"
                )
            }
            Self::TooLargeEncoding { encoded_len, limit } => {
                write!(
                    f,
                    "canonical encoding is {encoded_len} bytes (limit {limit})"
                )
            }
        }
    }
}

impl std::error::Error for ManifestError {}

pub(super) fn validate_parts(parts: &ManifestParts) -> Result<(), ManifestError> {
    validate_patches(parts.patches())?;
    validate_abi(parts.abi())?;
    validate_capabilities(parts.capabilities())?;
    validate_resources(parts.resources())
}

fn validate_patches(patches: &[PatchId]) -> Result<(), ManifestError> {
    if patches.len() > MAX_PATCHES {
        return Err(ManifestError::TooManyPatches {
            actual: patches.len(),
            limit: MAX_PATCHES,
        });
    }
    let mut seen = HashSet::with_capacity(patches.len());
    for patch in patches {
        if !seen.insert(patch.as_str()) {
            return Err(ManifestError::DuplicatePatch { id: patch.clone() });
        }
    }
    for pair in patches.windows(2) {
        if pair[0] > pair[1] {
            return Err(ManifestError::UnsortedPatch {
                previous: pair[0].clone(),
                next: pair[1].clone(),
            });
        }
    }
    Ok(())
}

fn validate_abi(abi: &[AbiContract]) -> Result<(), ManifestError> {
    if abi.is_empty() {
        return Err(ManifestError::NoAbiContract);
    }
    if abi.len() > MAX_ABI_CONTRACTS {
        return Err(ManifestError::TooManyAbiContracts {
            actual: abi.len(),
            limit: MAX_ABI_CONTRACTS,
        });
    }
    let mut seen = HashSet::with_capacity(abi.len());
    for contract in abi {
        if !seen.insert(contract.id().as_str()) {
            return Err(ManifestError::DuplicateAbi {
                id: contract.id().clone(),
            });
        }
    }
    for pair in abi.windows(2) {
        if pair[0].id() > pair[1].id() {
            return Err(ManifestError::UnsortedAbi {
                previous: pair[0].id().clone(),
                next: pair[1].id().clone(),
            });
        }
    }
    Ok(())
}

fn validate_capabilities(capabilities: &[CapabilityId]) -> Result<(), ManifestError> {
    if capabilities.len() > MAX_CAPABILITIES {
        return Err(ManifestError::TooManyCapabilities {
            actual: capabilities.len(),
            limit: MAX_CAPABILITIES,
        });
    }
    let mut seen = HashSet::with_capacity(capabilities.len());
    for capability in capabilities {
        if !seen.insert(capability.as_str()) {
            return Err(ManifestError::DuplicateCapability {
                id: capability.clone(),
            });
        }
    }
    for pair in capabilities.windows(2) {
        if pair[0] > pair[1] {
            return Err(ManifestError::UnsortedCapability {
                previous: pair[0].clone(),
                next: pair[1].clone(),
            });
        }
    }
    Ok(())
}

fn validate_resources(resources: &[ResourceEntry]) -> Result<(), ManifestError> {
    if resources.is_empty() {
        return Err(ManifestError::NoResource);
    }
    if resources.len() > MAX_RESOURCES {
        return Err(ManifestError::TooManyResources {
            actual: resources.len(),
            limit: MAX_RESOURCES,
        });
    }
    let mut seen_ids = HashSet::with_capacity(resources.len());
    for entry in resources {
        if !seen_ids.insert(entry.id().as_str()) {
            return Err(ManifestError::DuplicateResourceId {
                id: entry.id().clone(),
            });
        }
    }
    let mut seen_paths = HashSet::with_capacity(resources.len());
    for entry in resources {
        if !seen_paths.insert(entry.path().as_str()) {
            return Err(ManifestError::DuplicateResourcePath {
                path: entry.path().clone(),
            });
        }
    }
    for pair in resources.windows(2) {
        if pair[0].id() > pair[1].id() {
            return Err(ManifestError::UnsortedResources {
                previous: pair[0].id().clone(),
                next: pair[1].id().clone(),
            });
        }
    }
    Ok(())
}
