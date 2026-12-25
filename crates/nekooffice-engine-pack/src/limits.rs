//! Frozen numeric bounds for manifest schema version 1.

pub const MANIFEST_SCHEMA_VERSION: u16 = 1;
pub const MAX_MANIFEST_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_RESOURCES: usize = 4096;
pub const MAX_PATCHES: usize = 64;
pub const MAX_ABI_CONTRACTS: usize = 16;
pub const MAX_CAPABILITIES: usize = 64;
pub const MAX_STABLE_ID_BYTES: usize = 64;
pub const MAX_VERSION_BYTES: usize = 64;
pub const MAX_BUILD_ID_BYTES: usize = 128;
pub const MAX_RESOURCE_PATH_BYTES: usize = 512;
pub const MAX_RESOURCE_PATH_SEGMENT_BYTES: usize = 255;
pub const MAX_JSON_DEPTH: usize = 16;
