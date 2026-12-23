//! Pure DTO and port for the NKO-129 fresh empty root protocol: raw path and
//! record bytes, bounded observations and pre-mkdir refusal reasons. No
//! filesystem access, record parsing or authority lives here.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub const ROOT_RECORD_LEAF: &str = ".nekooffice-root";
pub const MAX_ROOT_RECORD_BYTES: usize = 4112;
pub const MAX_ROOT_RECORD_READ_BYTES: usize = 4113;
pub const MIN_ROOT_RECORD_TARGET_BYTES: usize = 1;
pub const MAX_ROOT_RECORD_TARGET_BYTES: usize = 4096;
pub const FRESH_ROOT_GUARD_COUNT: usize = 2;

macro_rules! getters {
    (ref { $($name:ident() -> $ty:ty => $field:tt),* $(,)? }) => {
        $(pub fn $name(&self) -> $ty { &self.$field })*
    };
    ($($name:ident() -> $ty:ty => $field:tt),* $(,)?) => {
        $(pub fn $name(&self) -> $ty { self.$field })*
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshRootError {
    Empty,
    NulByte,
    Relative,
    CurrentDirectory,
    ParentDirectory,
    EmptySegment,
    LeafSeparator,
    DuplicateLeaf,
    TargetTooLong,
    RecordTooLong,
    RecordEmpty,
}
impl fmt::Display for FreshRootError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}
impl std::error::Error for FreshRootError {}
// `/` is allowed; all other checks run on raw bytes before any normalization
// so `.`, `..`, repeated or trailing separators cannot be reinterpreted later.
fn validate_base(bytes: &[u8]) -> Result<(), FreshRootError> {
    if bytes.is_empty() {
        return Err(FreshRootError::Empty);
    }
    if bytes.contains(&0) {
        return Err(FreshRootError::NulByte);
    }
    if bytes[0] != b'/' {
        return Err(FreshRootError::Relative);
    }
    if bytes == b"/" {
        return Ok(());
    }
    for segment in bytes[1..].split(|byte| *byte == b'/') {
        match segment {
            [] => return Err(FreshRootError::EmptySegment),
            b"." => return Err(FreshRootError::CurrentDirectory),
            b".." => return Err(FreshRootError::ParentDirectory),
            _ => {}
        }
    }
    Ok(())
}
fn validate_leaf(bytes: &[u8]) -> Result<(), FreshRootError> {
    if bytes.is_empty() {
        return Err(FreshRootError::Empty);
    }
    if bytes.contains(&0) {
        return Err(FreshRootError::NulByte);
    }
    if bytes.contains(&b'/') {
        return Err(FreshRootError::LeafSeparator);
    }
    match bytes {
        b"." => Err(FreshRootError::CurrentDirectory),
        b".." => Err(FreshRootError::ParentDirectory),
        _ => Ok(()),
    }
}
fn join_raw(base: &OsStr, leaf: &OsStr) -> OsString {
    let mut bytes = base.as_bytes().to_vec();
    if !bytes.ends_with(b"/") {
        bytes.push(b'/');
    }
    bytes.extend_from_slice(leaf.as_bytes());
    OsString::from_vec(bytes)
}
/// Validated raw base, leaves and bounded record bytes; Debug hides bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct FreshRootRequest(OsString, OsString, [OsString; 2], Vec<u8>);
impl FreshRootRequest {
    pub fn new(
        base: impl Into<OsString>,
        target_leaf: impl Into<OsString>,
        guard_one: impl Into<OsString>,
        guard_two: impl Into<OsString>,
        record_bytes: impl Into<Vec<u8>>,
    ) -> Result<Self, FreshRootError> {
        let (base, target_leaf) = (base.into(), target_leaf.into());
        let guards = [guard_one.into(), guard_two.into()];
        let record_bytes = record_bytes.into();
        validate_base(base.as_bytes())?;
        validate_leaf(target_leaf.as_bytes())?;
        for guard in &guards {
            validate_leaf(guard.as_bytes())?;
        }
        let leaves = [&target_leaf, &guards[0], &guards[1]];
        let duplicate = leaves.iter().enumerate().any(|(index, leaf)| {
            leaves[index + 1..]
                .iter()
                .any(|other| leaf.as_bytes() == other.as_bytes())
        });
        if duplicate {
            return Err(FreshRootError::DuplicateLeaf);
        }
        if record_bytes.is_empty() {
            return Err(FreshRootError::RecordEmpty);
        }
        if record_bytes.len() > MAX_ROOT_RECORD_BYTES {
            return Err(FreshRootError::RecordTooLong);
        }
        let request = Self(base, target_leaf, guards, record_bytes);
        if request.target_path().as_bytes().len() > MAX_ROOT_RECORD_TARGET_BYTES {
            return Err(FreshRootError::TargetTooLong);
        }
        Ok(request)
    }
    getters! { ref { base() -> &OsStr => 0, target_leaf() -> &OsStr => 1, record_bytes() -> &[u8] => 3 } }
    pub fn guard_leaves(&self) -> [&OsStr; 2] {
        [&self.2[0], &self.2[1]]
    }
    pub fn target_path(&self) -> OsString {
        join_raw(&self.0, &self.1)
    }
    pub fn max_record_read_bytes(&self) -> usize {
        MAX_ROOT_RECORD_READ_BYTES
    }
}
impl fmt::Debug for FreshRootRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.0.as_bytes().len() + self.1.as_bytes().len() + self.3.len();
        write!(f, "FreshRootRequest({n})")
    }
}
/// One observed directory entry name; Debug prints only its length.
#[derive(Clone, PartialEq, Eq)]
pub struct FreshRootEntry(OsString);
impl FreshRootEntry {
    pub fn new(raw: impl Into<OsString>) -> Result<Self, FreshRootError> {
        let raw = raw.into();
        validate_leaf(raw.as_bytes())?;
        Ok(Self(raw))
    }
    getters! { ref { as_os_str() -> &OsStr => 0 } }
}
impl fmt::Debug for FreshRootEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FreshRootEntry({})", self.0.as_bytes().len())
    }
}
/// At most two entries are ever represented; more than one means non-empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FreshRootEntries {
    Empty,
    One(FreshRootEntry),
    MoreThanOne,
}
/// Bounded raw bytes from the record file; Debug never prints the bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct FreshRootRecordFile(bool, Vec<u8>);
impl FreshRootRecordFile {
    pub fn new(regular: bool, bytes: impl Into<Vec<u8>>) -> Result<Self, FreshRootError> {
        let bytes = bytes.into();
        if bytes.len() > MAX_ROOT_RECORD_READ_BYTES {
            return Err(FreshRootError::RecordTooLong);
        }
        Ok(Self(regular, bytes))
    }
    getters! { regular() -> bool => 0 }
    getters! { ref { bytes() -> &[u8] => 1 } }
}
impl fmt::Debug for FreshRootRecordFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FreshRootRecordFile({}, {})", self.0, self.1.len())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FreshRootRecordObservation {
    Absent,
    Present(FreshRootRecordFile),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshRootGuardState {
    Absent,
    Present,
}
/// Raw fstat identity plus the structural gates checked by migration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FreshRootDirectoryObservation(u64, u64, u32, u32, bool, bool, bool);
impl FreshRootDirectoryObservation {
    #[rustfmt::skip]
    pub const fn new(dev: u64, ino: u64, uid: u32, mode: u32, is_directory: bool,
        owner_matches_euid: bool, path_matches_fd: bool) -> Self {
        Self(dev, ino, uid, mode, is_directory, owner_matches_euid, path_matches_fd)
    }
    getters! {
        dev() -> u64 => 0, ino() -> u64 => 1, uid() -> u32 => 2, mode() -> u32 => 3,
        is_directory() -> bool => 4, owner_matches_euid() -> bool => 5, path_matches_fd() -> bool => 6
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreshRootObservation(
    FreshRootEntries,
    FreshRootRecordObservation,
    [FreshRootGuardState; 2],
    FreshRootDirectoryObservation,
    bool,
    bool,
);
impl FreshRootObservation {
    #[rustfmt::skip]
    pub fn new(entries: FreshRootEntries, record: FreshRootRecordObservation,
        guards: [FreshRootGuardState; 2], directory: FreshRootDirectoryObservation,
        base_sync_confirmed: bool, commit_confirmed: bool) -> Self {
        Self(entries, record, guards, directory, base_sync_confirmed, commit_confirmed)
    }
    getters! { guards() -> [FreshRootGuardState; 2] => 2, directory() -> FreshRootDirectoryObservation => 3, base_sync_confirmed() -> bool => 4, commit_confirmed() -> bool => 5 }
    getters! { ref { entries() -> &FreshRootEntries => 0, record() -> &FreshRootRecordObservation => 1 } }
}
/// Finite pre-mkdir refusal reasons; no path, OS error or UI text payload.
/// BaseMissing/BaseNotDirectory/BasePermissionDenied/BaseUnavailable classify
/// base opening before mkdir; UnsafeBase and Unsupported fail closed; GuardPresent
/// means the pre-mkdir three-leaf gate found a present leaf; Cancelled is a
/// pre-mkdir cancellation with no side effect. AlreadyPresent stays separate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreshRootRefusal {
    BaseMissing,
    BaseNotDirectory,
    BasePermissionDenied,
    BaseUnavailable,
    UnsafeBase,
    Unsupported,
    GuardPresent,
    Cancelled,
}
/// Create and observe outcomes stay separate; raw observations are adapter
/// DTOs, not authority. Observed outcomes yield only ObservedEmptySnapshot.
#[derive(Debug, PartialEq, Eq)]
pub enum FreshRootCreateOutcome {
    CreatedConfirmed(FreshRootObservation),
    RefusedNoChange(FreshRootRefusal),
    AlreadyPresent,
    MayHaveChanged,
    Indeterminate,
}
#[derive(Debug, PartialEq, Eq)]
pub enum FreshRootObserveOutcome {
    Observed(FreshRootObservation),
    Indeterminate,
}
/// Cloneable cancellation flag shared with the blocking adapter; checked at
/// adapter command boundaries and never tied to UI signals.
#[derive(Clone, Debug, Default)]
pub struct CancelFlag {
    flag: Arc<AtomicBool>,
}
impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}
/// Injected root port; `&self` calls keep no shared mutable transaction and
/// cancellation must be readable at each adapter command boundary.
pub trait FreshRootPort: Send + Sync {
    fn create(&self, request: &FreshRootRequest, cancel: &CancelFlag) -> FreshRootCreateOutcome;
    fn observe(&self, request: &FreshRootRequest) -> FreshRootObserveOutcome;
}
