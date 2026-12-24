//! Pure model, policy and port DTOs for the NKO-106 Markdown save-history slice.
//!
//! Filesystem IO, clock and randomness are injected by callers; this module
//! only freezes identities, bounded limits and deterministic decision tables.

use std::fmt;
use std::num::NonZeroU64;

use crate::Fingerprint;
use crate::selected_file::{CancelFlag, CreatedFileBaseline, SelectedFileTarget};

pub const MAX_HISTORY_VERSION_BYTES: usize = 20 * 1024 * 1024;
pub const MAX_HISTORY_HEADER_BYTES: usize = 4096;
pub const MAX_ORDINARY_HISTORY_VERSIONS: usize = 10;
/// Product create/open/replace flows are bounded to 8 MiB; history records
/// larger than this exist only in synthetic port tests.
pub const MAX_PRODUCT_HISTORY_CONTENT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HistoryRootEpoch(u64);

impl HistoryRootEpoch {
    pub fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(|_| Self(value))
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

/// Random per-document identity; never derived from the target path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HistoryDocumentKey(String);

impl HistoryDocumentKey {
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        valid_leaf(&value).then_some(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Salted path lookup key. It is never treated as document ownership.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HistoryPathKey(String);

impl HistoryPathKey {
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        valid_leaf(&value).then_some(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HistoryBindingId(String);

impl HistoryBindingId {
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        valid_leaf(&value).then_some(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Sequence and nonce identity; always a single safe leaf when encoded.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HistoryVersionId(String);

impl HistoryVersionId {
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        valid_leaf(&value).then_some(Self(value))
    }

    pub fn for_sequence(sequence: u64, nonce: &[u8; 16]) -> Self {
        Self(format!("{sequence:020}-{}", hex(nonce)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn valid_leaf(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

pub fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryVersionState {
    Ordinary,
    Unreconciled,
    Unique,
}

impl HistoryVersionState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ordinary => "ordinary",
            Self::Unreconciled => "unreconciled",
            Self::Unique => "unique",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "ordinary" => Some(Self::Ordinary),
            "unreconciled" => Some(Self::Unreconciled),
            "unique" => Some(Self::Unique),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryProvenance {
    CurrentDocument,
    EarlierPathNeedConfirm,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryVersionSummary {
    pub document_key: HistoryDocumentKey,
    pub version_id: HistoryVersionId,
    pub sequence: u64,
    pub captured_at_ms: u64,
    pub bytes_len: u64,
    pub state: HistoryVersionState,
    pub old_fingerprint: Fingerprint,
    pub candidate_fingerprint: Fingerprint,
    pub provenance: HistoryProvenance,
}

impl HistoryVersionSummary {
    pub fn requires_confirmation(&self) -> bool {
        self.provenance == HistoryProvenance::EarlierPathNeedConfirm
    }

    pub fn is_protected(&self) -> bool {
        matches!(
            self.state,
            HistoryVersionState::Unreconciled | HistoryVersionState::Unique
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryCaptureRequest {
    pub root_epoch: HistoryRootEpoch,
    pub target: SelectedFileTarget,
    pub baseline: CreatedFileBaseline,
    pub candidate_fingerprint: Fingerprint,
    pub attempt: u64,
    pub nonce: [u8; 16],
    pub captured_at_ms: u64,
}

#[derive(Clone, PartialEq, Eq)]
pub struct StagedHistory {
    pub document_key: HistoryDocumentKey,
    pub path_key: HistoryPathKey,
    pub binding_id: HistoryBindingId,
    pub version_id: HistoryVersionId,
    pub sequence: u64,
    pub old_fingerprint: Fingerprint,
    pub candidate_fingerprint: Fingerprint,
    pub bytes_len: u64,
    pub captured_at_ms: u64,
    pub target: SelectedFileTarget,
}

impl fmt::Debug for StagedHistory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StagedHistory")
            .field("document_key_len", &self.document_key.as_str().len())
            .field("path_key_len", &self.path_key.as_str().len())
            .field("version_id_len", &self.version_id.as_str().len())
            .field("sequence", &self.sequence)
            .field("bytes_len", &self.bytes_len)
            .finish()
    }
}

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryCaptureOutcome {
    Staged(StagedHistory),
    Empty,
    Changed,
    TooLarge,
    Missing,
    Unsafe,
    Cancelled,
    StaleRoot,
    Unavailable,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HistoryConfirmOutcome {
    Committed { pruned: u64 },
    CommittedPruneDeferred,
    PendingReconcile,
    StaleRoot,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HistoryCleanupOutcome {
    Discarded,
    NotFound,
    StaleRoot,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HistoryProtectOutcome {
    Protected,
    NotFound,
    StaleRoot,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryReconcileRequest {
    pub root_epoch: HistoryRootEpoch,
    pub target: SelectedFileTarget,
    pub baseline: CreatedFileBaseline,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HistoryReconcileOutcome {
    Reconciled,
    Unavailable,
    StaleRoot,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryListRequest {
    pub root_epoch: HistoryRootEpoch,
    pub target: SelectedFileTarget,
    pub baseline: CreatedFileBaseline,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HistoryListOutcome {
    Listed(Vec<HistoryVersionSummary>),
    Unavailable,
    StaleRoot,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryReadRequest {
    pub root_epoch: HistoryRootEpoch,
    pub target: SelectedFileTarget,
    pub document_key: HistoryDocumentKey,
    pub version_id: HistoryVersionId,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HistoryReadOutcome {
    Read {
        summary: HistoryVersionSummary,
        bytes: Vec<u8>,
        content_fingerprint: Fingerprint,
    },
    NotFound,
    IntegrityFailed,
    TooLarge,
    StaleRoot,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryConfirmRequest {
    pub root_epoch: HistoryRootEpoch,
    pub staged: StagedHistory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryDiscardRequest {
    pub root_epoch: HistoryRootEpoch,
    pub staged: StagedHistory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryProtectRequest {
    pub root_epoch: HistoryRootEpoch,
    pub document_key: HistoryDocumentKey,
    pub version_id: HistoryVersionId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryReconcileAllRequest {
    pub root_epoch: HistoryRootEpoch,
    pub target: SelectedFileTarget,
    pub baseline: CreatedFileBaseline,
    pub current_fingerprint: Option<Fingerprint>,
}

pub trait SaveHistoryPort: Send + Sync {
    fn capture_old_version(
        &self,
        request: &HistoryCaptureRequest,
        cancel: &CancelFlag,
    ) -> HistoryCaptureOutcome;

    fn confirm_published(
        &self,
        request: &HistoryConfirmRequest,
        cancel: &CancelFlag,
    ) -> HistoryConfirmOutcome;

    fn discard_unpublished(
        &self,
        request: &HistoryDiscardRequest,
        cancel: &CancelFlag,
    ) -> HistoryCleanupOutcome;

    fn protect_unreconciled(
        &self,
        request: &HistoryProtectRequest,
        cancel: &CancelFlag,
    ) -> HistoryProtectOutcome;

    fn reconcile(
        &self,
        request: &HistoryReconcileRequest,
        cancel: &CancelFlag,
    ) -> HistoryReconcileOutcome;

    fn list(&self, request: &HistoryListRequest, cancel: &CancelFlag) -> HistoryListOutcome;

    fn read_version(&self, request: &HistoryReadRequest, cancel: &CancelFlag)
    -> HistoryReadOutcome;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReconcileDecision {
    Published,
    NotPublished,
    Unresolved,
}

/// Pure pending reconciliation table. Missing/unreadable target is Unresolved,
/// never proof that the replace did not happen. Identical old/candidate content
/// is also Unresolved so an ambiguous record stays protected.
pub fn classify_reconcile(
    current: Option<&Fingerprint>,
    old: &Fingerprint,
    candidate: &Fingerprint,
) -> ReconcileDecision {
    let Some(current) = current else {
        return ReconcileDecision::Unresolved;
    };
    if old == candidate {
        return ReconcileDecision::Unresolved;
    }
    if current == candidate {
        ReconcileDecision::Published
    } else if current == old {
        ReconcileDecision::NotPublished
    } else {
        ReconcileDecision::Unresolved
    }
}

/// Select only ordinary entries over the cap, oldest first. Unreconciled and
/// Unique entries are never selected or counted against the ordinary cap.
pub fn select_ordinary_prune(
    entries: &[HistoryVersionSummary],
    max_ordinary: usize,
) -> Vec<HistoryVersionId> {
    let mut ordinary: Vec<&HistoryVersionSummary> = entries
        .iter()
        .filter(|entry| entry.state == HistoryVersionState::Ordinary)
        .collect();
    if ordinary.len() <= max_ordinary {
        return Vec::new();
    }
    ordinary.sort_by_key(|entry| (entry.sequence, entry.version_id.as_str()));
    let remove = ordinary.len() - max_ordinary;
    ordinary
        .into_iter()
        .take(remove)
        .map(|entry| entry.version_id.clone())
        .collect()
}

pub fn version_sequence_from_id(version_id: &HistoryVersionId) -> Option<u64> {
    version_id.as_str().split('-').next()?.parse().ok()
}

#[cfg(test)]
#[path = "save_history/tests.rs"]
mod tests;
