//! Bounded read-only top-level inventory DTOs for the legacy-root preview
//! protocol (NKO-118/129). No filesystem IO, creation, migration or root
//! verification lives here; an injected [`RootInventoryPort`] supplies every OS
//! result.
//!
//! The listing is a bounded prefix, not a complete or migratable inventory.
//! Names keep their raw bytes for ordering and display; all presentation goes
//! through [`escape_inventory_display`] and must never be fed back to the OS.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::OsStrExt;

use crate::root_probe::CandidateRoot;

pub const ROOT_INVENTORY_MAX_ENTRIES: usize = 32;
pub const ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES: usize = 4096;
pub const ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES: usize = 255;

/// Minimum listed name bytes for `TotalNameBytes` truncation: the next entry
/// must be a valid non-dot name of at most 255 bytes, so the listed total must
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

macro_rules! finite_error {
    ($name:ty) => {
        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{self:?}")
            }
        }
        impl std::error::Error for $name {}
    };
}

/// Validated request holding only an already-validated raw candidate root.
/// Debug prints only the raw byte length so presentation never leaks bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct RootInventoryRequest {
    root: CandidateRoot,
}

impl RootInventoryRequest {
    pub fn new(root: CandidateRoot) -> Self {
        Self { root }
    }
    pub fn root(&self) -> &CandidateRoot {
        &self.root
    }
    /// Presentation-only escaped root path using the shared inventory escaper.
    pub fn root_escaped_display(&self) -> String {
        escape_inventory_display(self.root.as_os_str())
    }
}

impl fmt::Debug for RootInventoryRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "RootInventoryRequest(root_len={})",
            self.root.as_os_str().as_bytes().len()
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootInventoryNameError {
    Empty,
    NulByte,
    Separator,
    CurrentDirectory,
    ParentDirectory,
    EntryNameTooLong,
}

finite_error!(RootInventoryNameError);

fn validate_name_bytes(bytes: &[u8]) -> Result<(), RootInventoryNameError> {
    if bytes.is_empty() {
        return Err(RootInventoryNameError::Empty);
    }
    if bytes.contains(&0) {
        return Err(RootInventoryNameError::NulByte);
    }
    if bytes.contains(&b'/') {
        return Err(RootInventoryNameError::Separator);
    }
    match bytes {
        b"." => return Err(RootInventoryNameError::CurrentDirectory),
        b".." => return Err(RootInventoryNameError::ParentDirectory),
        _ => {}
    }
    if bytes.len() > ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES {
        return Err(RootInventoryNameError::EntryNameTooLong);
    }
    Ok(())
}

/// One top-level entry name kept as raw bytes; Debug prints only its length.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RootInventoryName(OsString);

impl RootInventoryName {
    pub fn new(raw: impl Into<OsString>) -> Result<Self, RootInventoryNameError> {
        let raw = raw.into();
        validate_name_bytes(raw.as_bytes())?;
        Ok(Self(raw))
    }
    pub fn as_os_str(&self) -> &OsStr {
        &self.0
    }
    pub fn byte_len(&self) -> usize {
        self.0.as_bytes().len()
    }
    /// Presentation-only escaped name using the shared inventory escaper.
    pub fn escaped_display(&self) -> String {
        escape_inventory_display(&self.0)
    }
}

impl fmt::Debug for RootInventoryName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "RootInventoryName({})", self.0.as_bytes().len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RootInventoryEntryKind {
    Directory,
    RegularFile,
    Symlink,
    Fifo,
    Socket,
    BlockDevice,
    CharacterDevice,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootInventoryEntryError {
    RegularFileSizeMissing,
    NonRegularFileSizePresent,
}

finite_error!(RootInventoryEntryError);

/// One listed entry: only `RegularFile` carries a size (`Some`); every other
/// kind must carry `None`.
#[derive(Clone, PartialEq, Eq)]
pub struct RootInventoryEntry {
    name: RootInventoryName,
    kind: RootInventoryEntryKind,
    size_bytes: Option<u64>,
}

impl RootInventoryEntry {
    pub fn new(
        name: RootInventoryName,
        kind: RootInventoryEntryKind,
        size_bytes: Option<u64>,
    ) -> Result<Self, RootInventoryEntryError> {
        validate_entry_shape(kind, size_bytes)?;
        Ok(Self {
            name,
            kind,
            size_bytes,
        })
    }

    pub fn name(&self) -> &RootInventoryName {
        &self.name
    }
    pub fn kind(&self) -> RootInventoryEntryKind {
        self.kind
    }
    pub fn size_bytes(&self) -> Option<u64> {
        self.size_bytes
    }
}

impl fmt::Debug for RootInventoryEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "RootInventoryEntry(name={:?}, kind={:?}, size={:?})",
            self.name, self.kind, self.size_bytes
        )
    }
}

fn validate_entry_shape(
    kind: RootInventoryEntryKind,
    size_bytes: Option<u64>,
) -> Result<(), RootInventoryEntryError> {
    match (kind, size_bytes) {
        (RootInventoryEntryKind::RegularFile, Some(_)) => Ok(()),
        (RootInventoryEntryKind::RegularFile, None) => {
            Err(RootInventoryEntryError::RegularFileSizeMissing)
        }
        (_, Some(_)) => Err(RootInventoryEntryError::NonRegularFileSizePresent),
        (_, None) => Ok(()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootInventoryTruncation {
    EntryLimit,
    TotalNameBytes,
    EntryNameTooLong,
}

/// Sum of listed regular-file sizes; overflow is a finite state, not a panic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootInventorySizeTotal {
    Known(u64),
    Overflow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootInventoryListingError {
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

finite_error!(RootInventoryListingError);

fn validate_listing_name(bytes: &[u8]) -> Result<(), RootInventoryListingError> {
    match validate_name_bytes(bytes) {
        Ok(()) => Ok(()),
        Err(RootInventoryNameError::EntryNameTooLong) => {
            Err(RootInventoryListingError::EntryNameTooLong)
        }
        Err(_) => Err(RootInventoryListingError::InvalidName),
    }
}

fn summarize_entries(
    entries: &[RootInventoryEntry],
) -> Result<(usize, RootInventorySizeTotal), RootInventoryListingError> {
    if entries.len() > ROOT_INVENTORY_MAX_ENTRIES {
        return Err(RootInventoryListingError::TooManyEntries);
    }
    let mut total_name_bytes = 0usize;
    let mut size_sum: Option<u64> = Some(0);
    for (index, entry) in entries.iter().enumerate() {
        let bytes = entry.name.as_os_str().as_bytes();
        validate_listing_name(bytes)?;
        if entries[..index]
            .iter()
            .any(|previous| previous.name.as_os_str().as_bytes() == bytes)
        {
            return Err(RootInventoryListingError::DuplicateName);
        }
        total_name_bytes = total_name_bytes
            .checked_add(bytes.len())
            .ok_or(RootInventoryListingError::TotalNameBytesTooLong)?;
        if total_name_bytes > ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES {
            return Err(RootInventoryListingError::TotalNameBytesTooLong);
        }
        match (entry.kind, entry.size_bytes) {
            (RootInventoryEntryKind::RegularFile, Some(size)) => {
                size_sum = match size_sum {
                    Some(accumulated) => accumulated.checked_add(size),
                    None => None,
                };
            }
            (RootInventoryEntryKind::RegularFile, None) => {
                return Err(RootInventoryListingError::RegularFileSizeMissing);
            }
            (_, Some(_)) => {
                return Err(RootInventoryListingError::NonRegularFileSizePresent);
            }
            (_, None) => {}
        }
    }
    let size_total = match size_sum {
        Some(value) => RootInventorySizeTotal::Known(value),
        None => RootInventorySizeTotal::Overflow,
    };
    Ok((total_name_bytes, size_total))
}

fn validate_truncation(
    entry_count: usize,
    total_name_bytes: usize,
    truncated: Option<RootInventoryTruncation>,
) -> Result<(), RootInventoryListingError> {
    let consistent = match truncated {
        None => true,
        // Reaching 32 listed entries and seeing another non-dot entry has
        // priority over every other limit.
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
        Err(RootInventoryListingError::InconsistentTruncation)
    }
}

/// Bounded top-level listing: at most 32 entries, at most 4096 name bytes in
/// total, unique raw names, shape-consistent entries and a checked size sum.
/// `None` truncation means the adapter saw no further non-dot entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootInventoryListing {
    entries: Vec<RootInventoryEntry>,
    truncated: Option<RootInventoryTruncation>,
    size_total: RootInventorySizeTotal,
}

impl RootInventoryListing {
    /// Build a listing and compute the regular-file size total with
    /// `checked_add`; an overflowing sum becomes `Overflow`, never a panic.
    pub fn new(
        entries: Vec<RootInventoryEntry>,
        truncated: Option<RootInventoryTruncation>,
    ) -> Result<Self, RootInventoryListingError> {
        let (total_name_bytes, computed) = summarize_entries(&entries)?;
        validate_truncation(entries.len(), total_name_bytes, truncated)?;
        Ok(Self {
            entries,
            truncated,
            size_total: computed,
        })
    }
    /// Like [`Self::new`] but requires the caller-declared size total to match
    /// the checked recomputation; mismatched `Known`/`Overflow` combinations
    /// are rejected.
    pub fn from_parts(
        entries: Vec<RootInventoryEntry>,
        truncated: Option<RootInventoryTruncation>,
        size_total: RootInventorySizeTotal,
    ) -> Result<Self, RootInventoryListingError> {
        let (total_name_bytes, computed) = summarize_entries(&entries)?;
        if computed != size_total {
            return Err(RootInventoryListingError::SizeTotalMismatch);
        }
        validate_truncation(entries.len(), total_name_bytes, truncated)?;
        Ok(Self {
            entries,
            truncated,
            size_total: computed,
        })
    }
    /// Validation-boundary rehearsal seam: builds a listing without checking
    /// any invariant so downstream protocol validation can be exercised with
    /// malformed input. Production adapters must always use [`Self::new`].
    #[doc(hidden)]
    pub fn from_untrusted_parts(
        entries: Vec<(OsString, RootInventoryEntryKind, Option<u64>)>,
        truncated: Option<RootInventoryTruncation>,
        size_total: RootInventorySizeTotal,
    ) -> Self {
        let entries = entries
            .into_iter()
            .map(|(name, kind, size_bytes)| RootInventoryEntry {
                name: RootInventoryName(name),
                kind,
                size_bytes,
            })
            .collect();
        Self {
            entries,
            truncated,
            size_total,
        }
    }
    getters! { ref { entries() -> &[RootInventoryEntry] => entries } }
    getters! {
        truncated() -> Option<RootInventoryTruncation> => truncated,
        size_total() -> RootInventorySizeTotal => size_total,
    }
}

/// Finite read-only failure classes; no path, OS error text or UI wording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootInventoryFailure {
    RootMissing,
    RootNotDirectory,
    UnsafePath,
    PermissionDenied,
    Unsupported,
    Unavailable,
}

impl fmt::Display for RootInventoryFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::RootMissing => "legacy root is missing",
            Self::RootNotDirectory => "legacy root is not a directory",
            Self::UnsafePath => "legacy root path is unsafe",
            Self::PermissionDenied => "permission denied",
            Self::Unsupported => "read-only directory open is unsupported",
            Self::Unavailable => "legacy root is unavailable",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for RootInventoryFailure {}

/// Injected read-only listing port. `&self` keeps no shared mutable
/// transaction; implementations must never follow symlinks, recurse, read
/// file contents or open non-regular children.
pub trait RootInventoryPort: Send + Sync {
    fn list_top_level(
        &self,
        request: &RootInventoryRequest,
    ) -> Result<RootInventoryListing, RootInventoryFailure>;
}

/// Shared presentation escaper (design revision v2 G5): invalid UTF-8 bytes
/// become `\xNN`; backslash becomes `\\`; C0 and DEL become `\xNN`; C1 becomes
/// `\u{00XX}`; the listed bidi controls become `\u{XXXX}`; all other valid
/// characters stay as-is. Hex digits are uppercase. Presentation only: the
/// result must never be sent back to the OS.
pub fn escape_inventory_display(value: &OsStr) -> String {
    use std::fmt::Write as _;

    let mut escaped = String::new();
    let mut rest = value.as_bytes();
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                push_escaped_chars(&mut escaped, valid);
                break;
            }
            Err(error) => {
                let valid_up_to = error.valid_up_to();
                // `valid_up_to` is guaranteed to end on a UTF-8 boundary.
                let valid = std::str::from_utf8(&rest[..valid_up_to])
                    .expect("valid_up_to always splits valid UTF-8");
                push_escaped_chars(&mut escaped, valid);
                let invalid_len = error.error_len().unwrap_or(rest.len() - valid_up_to);
                for byte in &rest[valid_up_to..valid_up_to + invalid_len] {
                    write!(&mut escaped, "\\x{byte:02X}").expect("writing to a String cannot fail");
                }
                rest = &rest[valid_up_to + invalid_len..];
            }
        }
    }
    escaped
}

fn push_escaped_chars(escaped: &mut String, valid: &str) {
    use std::fmt::Write as _;

    for character in valid.chars() {
        let code = character as u32;
        if character == '\\' {
            escaped.push_str("\\\\");
        } else if code <= 0x1F || code == 0x7F {
            write!(escaped, "\\x{code:02X}").expect("writing to a String cannot fail");
        } else if (0x80..=0x9F).contains(&code) {
            // Distinct from invalid raw bytes `\x80`..`\x9F`.
            write!(escaped, "\\u{{{code:04X}}}").expect("writing to a String cannot fail");
        } else if is_bidi_control(code) {
            write!(escaped, "\\u{{{code:04X}}}").expect("writing to a String cannot fail");
        } else {
            escaped.push(character);
        }
    }
}

fn is_bidi_control(code: u32) -> bool {
    matches!(
        code,
        0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}
