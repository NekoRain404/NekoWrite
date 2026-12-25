//! NKO-127 engine pack manifest schema version 1 contract.
//!
//! Pure standard-library leaf crate: strict bounded JSON codec, manifest
//! validation, compatibility queries and injected discovery/resource-probe
//! ports. No filesystem, network, process, installation, activation, signing or
//! packaging behavior lives here; adapters and consumers arrive in NKO-130,
//! NKO-124 and NKO-501.

#![forbid(unsafe_code)]

mod check;
mod compat;
mod digest;
mod id;
mod json;
mod limits;
mod manifest;
mod path;
mod port;

pub use check::{check_pack, validate_resources};
pub use compat::{
    CompatibilityQuery, Incompatibility, QueryError, ResolveError, check_compatibility,
    resolve_compatible,
};
pub use digest::Sha256Digest;
pub use id::{
    AbiId, AbiVersion, BuildId, BuildTime, CapabilityId, EngineId, PatchId, ResourceId,
    SourceCommit, TargetId, VersionToken,
};
pub use limits::{
    MANIFEST_SCHEMA_VERSION, MAX_ABI_CONTRACTS, MAX_BUILD_ID_BYTES, MAX_CAPABILITIES,
    MAX_JSON_DEPTH, MAX_MANIFEST_BYTES, MAX_PATCHES, MAX_RESOURCE_PATH_BYTES, MAX_RESOURCES,
    MAX_STABLE_ID_BYTES, MAX_VERSION_BYTES,
};
pub use manifest::{
    AbiContract, EnginePackManifest, ManifestBytes, ManifestBytesError, ManifestDecodeError,
    ManifestError, ManifestParts, ResourceEntry, ResourceKind,
};
pub use path::ResourcePath;
pub use port::{
    CancelFlag, DiscoveryOutcome, DiscoveryRequest, EnginePackDiscoveryPort,
    EnginePackResourceProbePort, PackCheckOutcome, PackScope, ResourceProbeOutcome,
    ResourceProbeRequest, ResourceValidationFailure, ResourceValidationOutcome,
};
