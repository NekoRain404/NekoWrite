use std::ffi::OsString;

use nekooffice_migration::legacy_inventory::{
    LegacyInventorySummary, LegacyInventorySummaryEntry, LegacyInventoryTypeCounts,
    RootInventoryEntry, RootInventoryEntryKind, RootInventoryListing, RootInventorySizeTotal,
    RootInventoryTruncation,
};
use nekooffice_migration::preflight::{MIGRATION_MARKER_ID, Preflight};
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID,
    StartupEnvironment, plan_from_environment,
};
use std::os::unix::ffi::{OsStrExt, OsStringExt};

pub const TEST_BASE: &str = "/fixture-root/nko118-private";

pub fn preflight_for(base: &str) -> Preflight {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from(base)),
        home: None,
    });
    Preflight::from_plan(&plan).expect("valid preflight fixture")
}

pub fn preflight_for_raw(base: &[u8]) -> Preflight {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from_vec(base.to_vec())),
        home: None,
    });
    Preflight::from_plan(&plan).expect("valid raw preflight fixture")
}

pub fn outcome(id: &'static str, status: CandidateStatus) -> CandidateOutcome {
    CandidateOutcome { id, status }
}

pub fn legacy_only() -> Vec<CandidateOutcome> {
    vec![
        outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
        outcome(LEGACY_CANDIDATE_ID, CandidateStatus::PresentUnverified),
        outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
    ]
}

pub fn os(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

pub fn entry(bytes: &[u8], kind: RootInventoryEntryKind, size: Option<u64>) -> RootInventoryEntry {
    let name = nekooffice_migration::legacy_inventory::RootInventoryName::new(os(bytes))
        .expect("valid test name");
    RootInventoryEntry::new(name, kind, size).expect("valid test entry")
}

pub fn directory(bytes: &[u8]) -> RootInventoryEntry {
    entry(bytes, RootInventoryEntryKind::Directory, None)
}

pub fn regular(bytes: &[u8], size: u64) -> RootInventoryEntry {
    entry(bytes, RootInventoryEntryKind::RegularFile, Some(size))
}

pub fn listing(
    entries: Vec<RootInventoryEntry>,
    truncated: Option<RootInventoryTruncation>,
) -> RootInventoryListing {
    RootInventoryListing::new(entries, truncated).expect("valid listing fixture")
}

pub fn untrusted(
    entries: Vec<(Vec<u8>, RootInventoryEntryKind, Option<u64>)>,
    truncated: Option<RootInventoryTruncation>,
    size_total: RootInventorySizeTotal,
) -> RootInventoryListing {
    let parts = entries
        .into_iter()
        .map(|(bytes, kind, size)| (os(&bytes), kind, size))
        .collect();
    RootInventoryListing::from_untrusted_parts(parts, truncated, size_total)
}

pub fn summary(listing: &RootInventoryListing) -> LegacyInventorySummary {
    LegacyInventorySummary::from_listing(listing).expect("valid summary fixture")
}

pub fn summary_err(listing: &RootInventoryListing) -> LegacyInventorySummaryErrorAlias {
    LegacyInventorySummary::from_listing(listing).expect_err("malformed listing must be rejected")
}

pub type LegacyInventorySummaryErrorAlias =
    nekooffice_migration::legacy_inventory::LegacyInventorySummaryError;

pub fn unique_name(index: usize, len: usize) -> Vec<u8> {
    let prefix = format!("e{index:02}-");
    let mut bytes = prefix.into_bytes();
    assert!(bytes.len() <= len);
    bytes.resize(len, b'x');
    bytes
}

pub fn unique_directory(index: usize, len: usize) -> RootInventoryEntry {
    directory(&unique_name(index, len))
}

pub fn raw_base_bytes(base: &[u8], leaf: &[u8]) -> Vec<u8> {
    let mut bytes = base.to_vec();
    bytes.push(b'/');
    bytes.extend_from_slice(leaf);
    bytes
}

pub fn names(entries: &[LegacyInventorySummaryEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.display_name()).collect()
}

pub fn counts_equal(counts: &LegacyInventoryTypeCounts, expected: [usize; 8]) -> bool {
    [
        counts.directories(),
        counts.regular_files(),
        counts.symlinks(),
        counts.fifos(),
        counts.sockets(),
        counts.block_devices(),
        counts.character_devices(),
        counts.unknown(),
    ] == expected
}

pub fn assert_escaped_name(bytes: &[u8]) -> String {
    nekooffice_migration::escape_inventory_display(std::ffi::OsStr::from_bytes(bytes))
}
