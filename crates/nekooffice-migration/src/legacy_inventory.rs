//! NKO-118/129 legacy-root read-only inventory protocol.
//!
//! A [`LegacyInventoryBinding`] can only come from a complete unique
//! legacy-only `Preflight` check (new absent, legacy present-unverified, marker
//! absent) and grants no root verification, migration or service authority.
//! [`LegacyInventorySummary`] re-validates an injected listing and produces
//! only bounded presentation data: counts, a checked size total, truncation
//! and escaped display names. No filesystem IO, marker reads, root switching or
//! port calls happen here.

use std::ffi::OsStr;
use std::fmt;
use std::os::unix::ffi::OsStrExt;

pub use nekooffice_storage::root_inventory::{
    ROOT_INVENTORY_MAX_ENTRIES, ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES,
    ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES, RootInventoryEntry, RootInventoryEntryError,
    RootInventoryEntryKind, RootInventoryFailure, RootInventoryListing, RootInventoryListingError,
    RootInventoryName, RootInventoryNameError, RootInventoryPort, RootInventoryRequest,
    RootInventorySizeTotal, RootInventoryTruncation, escape_inventory_display,
};

use crate::preflight::{MIGRATION_MARKER_ID, Preflight, PreflightSummary};
use crate::{CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID};

/// Minimum listed name bytes for a `TotalNameBytes` truncation: the next entry
/// must be a non-dot name of at most 255 bytes, so the listed total must
/// already exceed `4096 - 255`.
const MIN_TOTAL_NAME_BYTES_FOR_TRUNCATION: usize =
    ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES - ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES + 1;

macro_rules! getters {
    (ref { $($name:ident() -> $ty:ty => $field:ident),* $(,)? }) => {
        $(pub fn $name(&self) -> $ty { &self.$field })*
    };
    ($($name:ident() -> $ty:ty => $field:ident),* $(,)?) => {
        $(pub fn $name(&self) -> $ty { self.$field })*
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyInventoryBindingError {
    NotCheckedLegacyOnly,
    ZeroGeneration,
    ZeroEpoch,
    TargetDerivationFailed,
}

impl fmt::Display for LegacyInventoryBindingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for LegacyInventoryBindingError {}

/// Read-only binding for one checked legacy-only snapshot. It derives only a
/// `RootInventoryRequest` for the legacy role and never converts into a
/// verified-root or migration authorization. Debug hides the raw root bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct LegacyInventoryBinding {
    request: RootInventoryRequest,
    generation: u64,
    epoch: u64,
}

impl fmt::Debug for LegacyInventoryBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "LegacyInventoryBinding(generation={}, epoch={}, root_len={})",
            self.generation,
            self.epoch,
            self.request.root().as_os_str().as_bytes().len()
        )
    }
}

impl LegacyInventoryBinding {
    /// Re-prove the complete unique three-target legacy-only outcome in
    /// `Preflight` fixed role order before deriving the request. Any malformed,
    /// reordered, contradictory or zeroed input is refused.
    pub fn from_checked_legacy(
        preflight: &Preflight,
        outcomes: &[CandidateOutcome],
        generation: u64,
        epoch: u64,
    ) -> Result<Self, LegacyInventoryBindingError> {
        if preflight.summary(outcomes) != PreflightSummary::LegacyLocationNeedsMigrationReview {
            return Err(LegacyInventoryBindingError::NotCheckedLegacyOnly);
        }
        let roles = [
            NEKOFFICE_CANDIDATE_ID,
            LEGACY_CANDIDATE_ID,
            MIGRATION_MARKER_ID,
        ];
        let targets = preflight.targets();
        if targets.len() != roles.len()
            || targets
                .iter()
                .zip(roles.iter())
                .any(|(target, role)| target.id != *role)
        {
            return Err(LegacyInventoryBindingError::TargetDerivationFailed);
        }
        // The summary check is order-insensitive, so re-prove fixed role order
        // and exact per-role statuses item by item instead of trusting it.
        if outcomes.len() != roles.len() {
            return Err(LegacyInventoryBindingError::NotCheckedLegacyOnly);
        }
        for (outcome, role) in outcomes.iter().zip(roles.iter()) {
            if outcome.id != *role {
                return Err(LegacyInventoryBindingError::NotCheckedLegacyOnly);
            }
        }
        let expected = [
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified,
            CandidateStatus::Absent,
        ];
        for (outcome, status) in outcomes.iter().zip(expected.iter()) {
            if outcome.status != *status {
                return Err(LegacyInventoryBindingError::NotCheckedLegacyOnly);
            }
        }
        if generation == 0 {
            return Err(LegacyInventoryBindingError::ZeroGeneration);
        }
        if epoch == 0 {
            return Err(LegacyInventoryBindingError::ZeroEpoch);
        }
        let legacy = targets
            .get(1)
            .ok_or(LegacyInventoryBindingError::TargetDerivationFailed)?;
        let request = RootInventoryRequest::new(legacy.root.clone());
        Ok(Self {
            request,
            generation,
            epoch,
        })
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn request(&self) -> &RootInventoryRequest {
        &self.request
    }

    /// Presentation-only escaped legacy root path for the shared preview text.
    pub fn root_escaped_display(&self) -> String {
        self.request.root_escaped_display()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegacyInventoryTypeCounts {
    directories: usize,
    regular_files: usize,
    symlinks: usize,
    fifos: usize,
    sockets: usize,
    block_devices: usize,
    character_devices: usize,
    unknown: usize,
}

impl LegacyInventoryTypeCounts {
    fn count_mut(&mut self, kind: RootInventoryEntryKind) -> &mut usize {
        match kind {
            RootInventoryEntryKind::Directory => &mut self.directories,
            RootInventoryEntryKind::RegularFile => &mut self.regular_files,
            RootInventoryEntryKind::Symlink => &mut self.symlinks,
            RootInventoryEntryKind::Fifo => &mut self.fifos,
            RootInventoryEntryKind::Socket => &mut self.sockets,
            RootInventoryEntryKind::BlockDevice => &mut self.block_devices,
            RootInventoryEntryKind::CharacterDevice => &mut self.character_devices,
            RootInventoryEntryKind::Unknown => &mut self.unknown,
        }
    }

    getters! {
        directories() -> usize => directories,
        regular_files() -> usize => regular_files,
        symlinks() -> usize => symlinks,
        fifos() -> usize => fifos,
        sockets() -> usize => sockets,
        block_devices() -> usize => block_devices,
        character_devices() -> usize => character_devices,
        unknown() -> usize => unknown,
    }
}

/// One presentation entry: escaped name only, never the raw name bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct LegacyInventorySummaryEntry {
    display_name: String,
    kind: RootInventoryEntryKind,
    size_bytes: Option<u64>,
}

impl LegacyInventorySummaryEntry {
    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    pub fn kind(&self) -> RootInventoryEntryKind {
        self.kind
    }

    pub fn size_bytes(&self) -> Option<u64> {
        self.size_bytes
    }
}

impl fmt::Debug for LegacyInventorySummaryEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "LegacyInventorySummaryEntry(display_name={:?}, kind={:?}, size={:?})",
            self.display_name, self.kind, self.size_bytes
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyInventorySummaryError {
    TooManyEntries,
    InvalidName,
    EntryNameTooLong,
    TotalNameBytesTooLong,
    DuplicateName,
    RegularFileSizeMissing,
    NonRegularFileSizePresent,
    SizeTotalMismatch,
    InconsistentTruncation,
}

impl fmt::Display for LegacyInventorySummaryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for LegacyInventorySummaryError {}

/// Validated presentation summary. `entries` are sorted by raw name bytes for
/// display only; when `truncated` is set this order covers only the bounded
/// prefix, not the complete directory, and `order_is_partial()` says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyInventorySummary {
    entries: Vec<LegacyInventorySummaryEntry>,
    type_counts: LegacyInventoryTypeCounts,
    size_total: RootInventorySizeTotal,
    truncated: Option<RootInventoryTruncation>,
    order_is_partial: bool,
}

impl LegacyInventorySummary {
    /// Re-validate every listing invariant (bounds, raw name shape, duplicates,
    /// kind/size pairing, checked size total and truncation consistency) and
    /// build escaped, byte-sorted display entries. No port call or IO.
    pub fn from_listing(
        listing: &RootInventoryListing,
    ) -> Result<Self, LegacyInventorySummaryError> {
        let entries = listing.entries();
        if entries.len() > ROOT_INVENTORY_MAX_ENTRIES {
            return Err(LegacyInventorySummaryError::TooManyEntries);
        }
        let mut total_name_bytes = 0usize;
        let mut type_counts = LegacyInventoryTypeCounts::default();
        let mut size_sum: Option<u64> = Some(0);
        let mut raw_entries: Vec<(Vec<u8>, RootInventoryEntryKind, Option<u64>)> =
            Vec::with_capacity(entries.len());
        for entry in entries {
            let bytes = entry.name().as_os_str().as_bytes();
            validate_summary_name(bytes)?;
            total_name_bytes = total_name_bytes
                .checked_add(bytes.len())
                .ok_or(LegacyInventorySummaryError::TotalNameBytesTooLong)?;
            if total_name_bytes > ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES {
                return Err(LegacyInventorySummaryError::TotalNameBytesTooLong);
            }
            if raw_entries
                .iter()
                .any(|(previous, _, _)| previous.as_slice() == bytes)
            {
                return Err(LegacyInventorySummaryError::DuplicateName);
            }
            let kind = entry.kind();
            let size_bytes = entry.size_bytes();
            match (kind, size_bytes) {
                (RootInventoryEntryKind::RegularFile, Some(size)) => {
                    size_sum = match size_sum {
                        Some(accumulated) => accumulated.checked_add(size),
                        None => None,
                    };
                }
                (RootInventoryEntryKind::RegularFile, None) => {
                    return Err(LegacyInventorySummaryError::RegularFileSizeMissing);
                }
                (_, Some(_)) => {
                    return Err(LegacyInventorySummaryError::NonRegularFileSizePresent);
                }
                (_, None) => {}
            }
            *type_counts.count_mut(kind) += 1;
            raw_entries.push((bytes.to_vec(), kind, size_bytes));
        }
        let computed_total = match size_sum {
            Some(value) => RootInventorySizeTotal::Known(value),
            None => RootInventorySizeTotal::Overflow,
        };
        if computed_total != listing.size_total() {
            return Err(LegacyInventorySummaryError::SizeTotalMismatch);
        }
        validate_summary_truncation(entries.len(), total_name_bytes, listing.truncated())?;
        // Raw byte order is the only stable order independent of locale; the
        // sort is confined to the listed prefix and rejects duplicates above.
        raw_entries.sort_by(|left, right| left.0.cmp(&right.0));
        let display_entries = raw_entries
            .into_iter()
            .map(|(bytes, kind, size_bytes)| LegacyInventorySummaryEntry {
                display_name: escape_inventory_display(OsStr::from_bytes(&bytes)),
                kind,
                size_bytes,
            })
            .collect();
        let truncated = listing.truncated();
        Ok(Self {
            entries: display_entries,
            type_counts,
            size_total: computed_total,
            truncated,
            order_is_partial: truncated.is_some(),
        })
    }

    getters! { ref {
        entries() -> &[LegacyInventorySummaryEntry] => entries,
        type_counts() -> &LegacyInventoryTypeCounts => type_counts,
    } }
    getters! {
        size_total() -> RootInventorySizeTotal => size_total,
        truncated() -> Option<RootInventoryTruncation> => truncated,
        order_is_partial() -> bool => order_is_partial,
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }
}

fn validate_summary_name(bytes: &[u8]) -> Result<(), LegacyInventorySummaryError> {
    if bytes.is_empty()
        || bytes.contains(&0)
        || bytes.contains(&b'/')
        || bytes == b"."
        || bytes == b".."
    {
        return Err(LegacyInventorySummaryError::InvalidName);
    }
    if bytes.len() > ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES {
        return Err(LegacyInventorySummaryError::EntryNameTooLong);
    }
    Ok(())
}

fn validate_summary_truncation(
    entry_count: usize,
    total_name_bytes: usize,
    truncated: Option<RootInventoryTruncation>,
) -> Result<(), LegacyInventorySummaryError> {
    let consistent = match truncated {
        None => true,
        Some(RootInventoryTruncation::EntryLimit) => entry_count == ROOT_INVENTORY_MAX_ENTRIES,
        Some(RootInventoryTruncation::TotalNameBytes) => {
            entry_count < ROOT_INVENTORY_MAX_ENTRIES
                && total_name_bytes >= MIN_TOTAL_NAME_BYTES_FOR_TRUNCATION
        }
        Some(RootInventoryTruncation::EntryNameTooLong) => entry_count < ROOT_INVENTORY_MAX_ENTRIES,
    };
    if consistent {
        Ok(())
    } else {
        Err(LegacyInventorySummaryError::InconsistentTruncation)
    }
}
