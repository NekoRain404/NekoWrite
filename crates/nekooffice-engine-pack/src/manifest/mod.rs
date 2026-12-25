//! Schema version 1 engine pack manifest types and admission rules.

use std::fmt;

use crate::digest::Sha256Digest;
use crate::id::{
    AbiId, AbiVersion, BuildId, BuildTime, CapabilityId, EngineId, PatchId, ResourceId,
    SourceCommit, TargetId, VersionToken,
};
use crate::limits::{MANIFEST_SCHEMA_VERSION, MAX_MANIFEST_BYTES};
use crate::path::ResourcePath;

mod codec;
mod validate;

pub use codec::ManifestDecodeError;
pub use validate::ManifestError;

/// Values already validated individually by their newtypes. Ordering, uniqueness,
/// emptiness, size limits and encoded length are checked only by
/// [`EnginePackManifest::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestParts {
    engine: EngineId,
    version: VersionToken,
    build_id: BuildId,
    source_commit: SourceCommit,
    build_time: BuildTime,
    patches: Vec<PatchId>,
    target: TargetId,
    abi: Vec<AbiContract>,
    capabilities: Vec<CapabilityId>,
    resources: Vec<ResourceEntry>,
}

impl ManifestParts {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        engine: EngineId,
        version: VersionToken,
        build_id: BuildId,
        source_commit: SourceCommit,
        build_time: BuildTime,
        patches: Vec<PatchId>,
        target: TargetId,
        abi: Vec<AbiContract>,
        capabilities: Vec<CapabilityId>,
        resources: Vec<ResourceEntry>,
    ) -> Self {
        Self {
            engine,
            version,
            build_id,
            source_commit,
            build_time,
            patches,
            target,
            abi,
            capabilities,
            resources,
        }
    }

    pub fn engine(&self) -> &EngineId {
        &self.engine
    }

    pub fn version(&self) -> &VersionToken {
        &self.version
    }

    pub fn build_id(&self) -> &BuildId {
        &self.build_id
    }

    pub fn source_commit(&self) -> &SourceCommit {
        &self.source_commit
    }

    pub fn build_time(&self) -> &BuildTime {
        &self.build_time
    }

    pub fn patches(&self) -> &[PatchId] {
        &self.patches
    }

    pub fn target(&self) -> &TargetId {
        &self.target
    }

    pub fn abi(&self) -> &[AbiContract] {
        &self.abi
    }

    pub fn capabilities(&self) -> &[CapabilityId] {
        &self.capabilities
    }

    pub fn resources(&self) -> &[ResourceEntry] {
        &self.resources
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbiContract {
    id: AbiId,
    version: AbiVersion,
}

impl AbiContract {
    pub fn new(id: AbiId, version: AbiVersion) -> Self {
        Self { id, version }
    }

    pub fn id(&self) -> &AbiId {
        &self.id
    }

    pub fn version(&self) -> AbiVersion {
        self.version
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Worker,
    Library,
    Data,
    Font,
    Runtime,
    Notice,
}

impl ResourceKind {
    pub fn parse(value: &str) -> Result<Self, ManifestError> {
        match value {
            "worker" => Ok(Self::Worker),
            "library" => Ok(Self::Library),
            "data" => Ok(Self::Data),
            "font" => Ok(Self::Font),
            "runtime" => Ok(Self::Runtime),
            "notice" => Ok(Self::Notice),
            _ => Err(ManifestError::InvalidResourceKind),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Worker => "worker",
            Self::Library => "library",
            Self::Data => "data",
            Self::Font => "font",
            Self::Runtime => "runtime",
            Self::Notice => "notice",
        }
    }
}

impl fmt::Display for ResourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceEntry {
    id: ResourceId,
    kind: ResourceKind,
    path: ResourcePath,
    size: u64,
    sha256: Sha256Digest,
}

impl ResourceEntry {
    pub fn new(
        id: ResourceId,
        kind: ResourceKind,
        path: ResourcePath,
        size: u64,
        sha256: Sha256Digest,
    ) -> Self {
        Self {
            id,
            kind,
            path,
            size,
            sha256,
        }
    }

    pub fn id(&self) -> &ResourceId {
        &self.id
    }

    pub fn kind(&self) -> ResourceKind {
        self.kind
    }

    pub fn path(&self) -> &ResourcePath {
        &self.path
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn sha256(&self) -> &Sha256Digest {
        &self.sha256
    }
}

/// Admitted schema 1 manifest. Every instance has validated collections and a
/// canonical encoding no larger than `MAX_MANIFEST_BYTES`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnginePackManifest {
    parts: ManifestParts,
}

impl EnginePackManifest {
    pub fn new(parts: ManifestParts) -> Result<Self, ManifestError> {
        validate::validate_parts(&parts)?;
        let encoded_len = codec::encode_parts(&parts).len();
        if encoded_len > MAX_MANIFEST_BYTES {
            return Err(ManifestError::TooLargeEncoding {
                encoded_len,
                limit: MAX_MANIFEST_BYTES,
            });
        }
        Ok(Self { parts })
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ManifestDecodeError> {
        codec::decode(bytes)
    }

    pub fn encode_canonical(&self) -> Vec<u8> {
        codec::encode_parts(&self.parts)
    }

    pub fn schema_version(&self) -> u16 {
        MANIFEST_SCHEMA_VERSION
    }

    pub fn engine(&self) -> &EngineId {
        self.parts.engine()
    }

    pub fn version(&self) -> &VersionToken {
        self.parts.version()
    }

    pub fn build_id(&self) -> &BuildId {
        self.parts.build_id()
    }

    pub fn source_commit(&self) -> &SourceCommit {
        self.parts.source_commit()
    }

    pub fn build_time(&self) -> &BuildTime {
        self.parts.build_time()
    }

    pub fn patches(&self) -> &[PatchId] {
        self.parts.patches()
    }

    pub fn target(&self) -> &TargetId {
        self.parts.target()
    }

    pub fn abi(&self) -> &[AbiContract] {
        self.parts.abi()
    }

    pub fn capabilities(&self) -> &[CapabilityId] {
        self.parts.capabilities()
    }

    pub fn resources(&self) -> &[ResourceEntry] {
        self.parts.resources()
    }
}

/// Bounded raw manifest bytes supplied by a discovery adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestBytes(Vec<u8>);

impl ManifestBytes {
    pub fn new(bytes: Vec<u8>) -> Result<Self, ManifestBytesError> {
        let actual = bytes.len();
        if actual > MAX_MANIFEST_BYTES {
            Err(ManifestBytesError::TooLarge {
                actual,
                limit: MAX_MANIFEST_BYTES,
            })
        } else {
            Ok(Self(bytes))
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestBytesError {
    TooLarge { actual: usize, limit: usize },
}

impl fmt::Display for ManifestBytesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { actual, limit } => {
                write!(f, "manifest bytes exceed limit {limit}: {actual} bytes")
            }
        }
    }
}

impl std::error::Error for ManifestBytesError {}
