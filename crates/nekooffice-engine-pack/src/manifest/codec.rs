//! Strict decode pipeline and canonical encoding for manifest schema version 1.

use std::fmt;

use crate::digest::Sha256Digest;
use crate::id::{
    AbiId, AbiVersion, BuildId, BuildTime, CapabilityId, EngineId, PatchId, ResourceId,
    SourceCommit, TargetId, VersionToken,
};
use crate::json::{self, JsonValue};
use crate::limits::{MANIFEST_SCHEMA_VERSION, MAX_MANIFEST_BYTES};
use crate::path::ResourcePath;

use super::{
    AbiContract, EnginePackManifest, ManifestError, ManifestParts, ResourceEntry, ResourceKind,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestDecodeError {
    TooLarge { actual: usize, limit: usize },
    InvalidUtf8,
    InvalidJson,
    UnsupportedSchema { found: u64 },
    Validation(ManifestError),
}

impl fmt::Display for ManifestDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { actual, limit } => {
                write!(f, "manifest exceeds limit {limit}: {actual} bytes")
            }
            Self::InvalidUtf8 => f.write_str("manifest is not valid UTF-8"),
            Self::InvalidJson => f.write_str("manifest is not valid schema JSON"),
            Self::UnsupportedSchema { found } => {
                write!(f, "unsupported manifest schema version: {found}")
            }
            Self::Validation(error) => write!(f, "manifest validation failed: {error}"),
        }
    }
}

impl std::error::Error for ManifestDecodeError {}

const TOP_LEVEL_KEYS: [&str; 11] = [
    "schema_version",
    "engine",
    "version",
    "build_id",
    "source_commit",
    "build_time",
    "patches",
    "target",
    "abi",
    "capabilities",
    "resources",
];

struct RawManifest {
    engine: String,
    version: String,
    build_id: String,
    source_commit: String,
    build_time: String,
    patches: Vec<String>,
    target: String,
    abi: Vec<(String, u32)>,
    capabilities: Vec<String>,
    resources: Vec<RawResource>,
}

struct RawResource {
    id: String,
    kind: String,
    path: String,
    size: u64,
    sha256: String,
}

pub(super) fn decode(bytes: &[u8]) -> Result<EnginePackManifest, ManifestDecodeError> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(ManifestDecodeError::TooLarge {
            actual: bytes.len(),
            limit: MAX_MANIFEST_BYTES,
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ManifestDecodeError::InvalidUtf8)?;
    let value = json::parse(text).ok_or(ManifestDecodeError::InvalidJson)?;
    check_schema_version(&value)?;
    let raw = decode_schema_v1(&value)?;
    let parts = validate_wire(raw).map_err(ManifestDecodeError::Validation)?;
    EnginePackManifest::new(parts).map_err(ManifestDecodeError::Validation)
}

fn check_schema_version(value: &JsonValue) -> Result<(), ManifestDecodeError> {
    let JsonValue::Object(entries) = value else {
        return Err(ManifestDecodeError::InvalidJson);
    };
    let mut found: Option<u64> = None;
    for (key, item) in entries {
        if key == "schema_version" {
            if found.is_some() {
                return Err(ManifestDecodeError::InvalidJson);
            }
            match item {
                JsonValue::UInt(version) => found = Some(*version),
                _ => return Err(ManifestDecodeError::InvalidJson),
            }
        }
    }
    let found = found.ok_or(ManifestDecodeError::InvalidJson)?;
    if found != u64::from(MANIFEST_SCHEMA_VERSION) {
        return Err(ManifestDecodeError::UnsupportedSchema { found });
    }
    Ok(())
}

fn decode_schema_v1(value: &JsonValue) -> Result<RawManifest, ManifestDecodeError> {
    let entries = strict_object(value, &TOP_LEVEL_KEYS)?;
    let JsonValue::UInt(1) = field(entries, "schema_version")? else {
        return Err(ManifestDecodeError::InvalidJson);
    };
    let patches = string_array(field(entries, "patches")?)?;
    let abi_values = array(field(entries, "abi")?)?;
    let mut abi = Vec::with_capacity(abi_values.len());
    for item in abi_values {
        let object = strict_object(item, &["id", "version"])?;
        let id = string_value(field(object, "id")?)?;
        let version = uint_value(field(object, "version")?)?;
        let version = u32::try_from(version).map_err(|_| ManifestDecodeError::InvalidJson)?;
        abi.push((id, version));
    }
    let capabilities = string_array(field(entries, "capabilities")?)?;
    let resource_values = array(field(entries, "resources")?)?;
    let mut resources = Vec::with_capacity(resource_values.len());
    for item in resource_values {
        let object = strict_object(item, &["id", "kind", "path", "size", "sha256"])?;
        resources.push(RawResource {
            id: string_value(field(object, "id")?)?,
            kind: string_value(field(object, "kind")?)?,
            path: string_value(field(object, "path")?)?,
            size: uint_value(field(object, "size")?)?,
            sha256: string_value(field(object, "sha256")?)?,
        });
    }
    Ok(RawManifest {
        engine: string_value(field(entries, "engine")?)?,
        version: string_value(field(entries, "version")?)?,
        build_id: string_value(field(entries, "build_id")?)?,
        source_commit: string_value(field(entries, "source_commit")?)?,
        build_time: string_value(field(entries, "build_time")?)?,
        patches,
        target: string_value(field(entries, "target")?)?,
        abi,
        capabilities,
        resources,
    })
}

fn strict_object<'a>(
    value: &'a JsonValue,
    keys: &[&str],
) -> Result<&'a [(String, JsonValue)], ManifestDecodeError> {
    let JsonValue::Object(entries) = value else {
        return Err(ManifestDecodeError::InvalidJson);
    };
    if entries.len() != keys.len() || entries.iter().any(|(key, _)| !keys.contains(&key.as_str())) {
        return Err(ManifestDecodeError::InvalidJson);
    }
    Ok(entries)
}

fn field<'a>(
    entries: &'a [(String, JsonValue)],
    key: &str,
) -> Result<&'a JsonValue, ManifestDecodeError> {
    entries
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
        .ok_or(ManifestDecodeError::InvalidJson)
}

fn string_value(value: &JsonValue) -> Result<String, ManifestDecodeError> {
    match value {
        JsonValue::String(text) => Ok(text.clone()),
        _ => Err(ManifestDecodeError::InvalidJson),
    }
}

fn uint_value(value: &JsonValue) -> Result<u64, ManifestDecodeError> {
    match value {
        JsonValue::UInt(number) => Ok(*number),
        _ => Err(ManifestDecodeError::InvalidJson),
    }
}

fn array(value: &JsonValue) -> Result<&[JsonValue], ManifestDecodeError> {
    match value {
        JsonValue::Array(items) => Ok(items),
        _ => Err(ManifestDecodeError::InvalidJson),
    }
}

fn string_array(value: &JsonValue) -> Result<Vec<String>, ManifestDecodeError> {
    array(value)?.iter().map(string_value).collect()
}

fn validate_wire(raw: RawManifest) -> Result<ManifestParts, ManifestError> {
    let engine = EngineId::parse(&raw.engine)?;
    let version = VersionToken::parse(&raw.version)?;
    let build_id = BuildId::parse(&raw.build_id)?;
    let source_commit = SourceCommit::parse(&raw.source_commit)?;
    let build_time = BuildTime::parse(&raw.build_time)?;
    let mut patches = Vec::with_capacity(raw.patches.len());
    for value in &raw.patches {
        patches.push(PatchId::parse(value)?);
    }
    let target = TargetId::parse(&raw.target)?;
    let mut abi = Vec::with_capacity(raw.abi.len());
    for (id, version) in raw.abi {
        let id = AbiId::parse(&id)?;
        let version = AbiVersion::new(version)?;
        abi.push(AbiContract::new(id, version));
    }
    let mut capabilities = Vec::with_capacity(raw.capabilities.len());
    for value in &raw.capabilities {
        capabilities.push(CapabilityId::parse(value)?);
    }
    let mut resources = Vec::with_capacity(raw.resources.len());
    for entry in raw.resources {
        let id = ResourceId::parse(&entry.id)?;
        let kind = ResourceKind::parse(&entry.kind)?;
        let path = ResourcePath::parse(&entry.path)?;
        let sha256 = Sha256Digest::parse(&entry.sha256)?;
        resources.push(ResourceEntry::new(id, kind, path, entry.size, sha256));
    }
    Ok(ManifestParts::new(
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
    ))
}

pub(super) fn encode_parts(parts: &ManifestParts) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'{');
    out.extend_from_slice(b"\"schema_version\":");
    json::write_u64(&mut out, u64::from(MANIFEST_SCHEMA_VERSION));
    out.extend_from_slice(b",\"engine\":");
    json::write_json_string(&mut out, parts.engine().as_str());
    out.extend_from_slice(b",\"version\":");
    json::write_json_string(&mut out, parts.version().as_str());
    out.extend_from_slice(b",\"build_id\":");
    json::write_json_string(&mut out, parts.build_id().as_str());
    out.extend_from_slice(b",\"source_commit\":");
    json::write_json_string(&mut out, parts.source_commit().as_str());
    out.extend_from_slice(b",\"build_time\":");
    json::write_json_string(&mut out, parts.build_time().as_str());
    out.extend_from_slice(b",\"patches\":[");
    for (index, patch) in parts.patches().iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        json::write_json_string(&mut out, patch.as_str());
    }
    out.extend_from_slice(b"],\"target\":");
    json::write_json_string(&mut out, parts.target().as_str());
    out.extend_from_slice(b",\"abi\":[");
    for (index, contract) in parts.abi().iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        out.extend_from_slice(b"{\"id\":");
        json::write_json_string(&mut out, contract.id().as_str());
        out.extend_from_slice(b",\"version\":");
        json::write_u64(&mut out, u64::from(contract.version().value()));
        out.push(b'}');
    }
    out.extend_from_slice(b"],\"capabilities\":[");
    for (index, capability) in parts.capabilities().iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        json::write_json_string(&mut out, capability.as_str());
    }
    out.extend_from_slice(b"],\"resources\":[");
    for (index, entry) in parts.resources().iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        out.extend_from_slice(b"{\"id\":");
        json::write_json_string(&mut out, entry.id().as_str());
        out.extend_from_slice(b",\"kind\":");
        json::write_json_string(&mut out, entry.kind().as_str());
        out.extend_from_slice(b",\"path\":");
        json::write_json_string(&mut out, entry.path().as_str());
        out.extend_from_slice(b",\"size\":");
        json::write_u64(&mut out, entry.size());
        out.extend_from_slice(b",\"sha256\":");
        json::write_json_string(&mut out, &entry.sha256().to_hex());
        out.push(b'}');
    }
    out.extend_from_slice(b"]}");
    out
}
