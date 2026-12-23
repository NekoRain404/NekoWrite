//! Pure presentation mapping for the read-only legacy folder preview: finite
//! error wording, validated summary text building and outcome state. No IO,
//! port call or root verification lives here.

use nekooffice_migration::{
    LegacyInventorySummary, RootInventoryEntryKind, RootInventoryFailure, RootInventorySizeTotal,
};

pub(super) const TITLE_TEXT: &str = "Legacy folder preview (read-only)";
pub(super) const NOTE_TEXT: &str =
    "Read-only list of top-level entries in the legacy folder. File contents are not read.";
pub(super) const ROOT_LABEL_TEXT: &str = "Legacy folder (unverified)";
pub(super) const BOUNDARY_TEXT: &str = "No entries or file contents are copied, created, modified, or migrated; filesystem access-time metadata may still be updated.";
pub(super) const RUNNING_MESSAGE_TEXT: &str =
    "Listing top-level entries (read-only). File contents are not read.";
pub(super) const RUNNING_NOTE_TEXT: &str = "Closing returns to Home; the read already in progress is not interrupted and its late result is discarded.";

const NO_CHANGE_SUFFIX: &str = " No entries or file contents were created, modified, or migrated.";
pub(super) const EMPTY_TEXT: &str = "No top-level entries were found.";
pub(super) const TRUNCATED_TEXT: &str =
    "Truncated: only a bounded prefix of top-level entries is shown. More entries may exist.";
pub(super) const SYMLINK_NOTE_TEXT: &str = "Symlink entries are listed without following them.";
pub(super) const SPECIAL_NOTE_TEXT: &str =
    "Special entries are listed from metadata only; they are not opened or read.";
pub(super) const SIZE_OVERFLOW_TEXT: &str =
    "Listed regular-file size total is too large to display safely.";

/// Finite preview error classes; each maps to one frozen English sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LegacyPreviewErrorKind {
    PermissionDenied,
    RootMissing,
    RootNotDirectory,
    UnsafePath,
    Unsupported,
    Unavailable,
    Busy,
    Stale,
    TicketExhausted,
    WorkerStopped,
    Malformed,
}

impl LegacyPreviewErrorKind {
    pub(super) fn message(self) -> String {
        let body = match self {
            Self::PermissionDenied => "The legacy folder could not be read: permission denied.",
            Self::RootMissing => "The legacy folder no longer exists. Re-run Check data locations.",
            Self::RootNotDirectory => "The legacy path is not a directory.",
            Self::UnsafePath => {
                "The legacy path is a symlink or contains a symlink; it was not followed."
            }
            Self::Unsupported => {
                "The required safe read-only directory open is not supported here; no fallback was attempted."
            }
            Self::Unavailable => {
                "The legacy folder could not be read because of an operating-system error."
            }
            Self::Busy => {
                "The previous read-only operation is still finishing; retry after it returns."
            }
            Self::Stale => {
                "The checked data locations are no longer current; re-run Check data locations."
            }
            Self::TicketExhausted => {
                "Could not start the preview because the in-memory ticket is exhausted."
            }
            Self::WorkerStopped => "The preview worker stopped unexpectedly.",
            Self::Malformed => "The preview result was malformed and was rejected.",
        };
        format!("{body}{NO_CHANGE_SUFFIX}")
    }

    fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::PermissionDenied | Self::Unavailable | Self::Malformed | Self::WorkerStopped
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum LegacyPreviewResult {
    Summary(LegacyInventorySummary),
    Error(String),
}

/// Outcome surface state: escaped legacy root for display, validated summary
/// or one finite error sentence, and whether Retry stays available.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LegacyPreviewOutcomeView {
    pub(super) root_display: String,
    pub(super) result: LegacyPreviewResult,
    pub(super) can_retry: bool,
}

impl LegacyPreviewOutcomeView {
    fn error(root_display: String, kind: LegacyPreviewErrorKind, retry_available: bool) -> Self {
        Self {
            root_display,
            result: LegacyPreviewResult::Error(kind.message()),
            can_retry: retry_available && kind.is_retryable(),
        }
    }

    pub(super) fn summary(
        root_display: String,
        summary: LegacyInventorySummary,
        retry_available: bool,
    ) -> Self {
        Self {
            root_display,
            result: LegacyPreviewResult::Summary(summary),
            can_retry: retry_available,
        }
    }

    pub(super) fn failure(
        root_display: String,
        failure: RootInventoryFailure,
        retry_available: bool,
    ) -> Self {
        let kind = match failure {
            RootInventoryFailure::RootMissing => LegacyPreviewErrorKind::RootMissing,
            RootInventoryFailure::RootNotDirectory => LegacyPreviewErrorKind::RootNotDirectory,
            RootInventoryFailure::UnsafePath => LegacyPreviewErrorKind::UnsafePath,
            RootInventoryFailure::PermissionDenied => LegacyPreviewErrorKind::PermissionDenied,
            RootInventoryFailure::Unsupported => LegacyPreviewErrorKind::Unsupported,
            RootInventoryFailure::Unavailable => LegacyPreviewErrorKind::Unavailable,
        };
        Self::error(root_display, kind, retry_available)
    }

    pub(super) fn busy(root_display: String) -> Self {
        Self::error(root_display, LegacyPreviewErrorKind::Busy, false)
    }

    pub(super) fn stale(root_display: String) -> Self {
        Self::error(root_display, LegacyPreviewErrorKind::Stale, false)
    }

    pub(super) fn ticket_exhausted(root_display: String) -> Self {
        Self::error(root_display, LegacyPreviewErrorKind::TicketExhausted, false)
    }

    pub(super) fn worker_stopped(root_display: String, retry_available: bool) -> Self {
        Self::error(
            root_display,
            LegacyPreviewErrorKind::WorkerStopped,
            retry_available,
        )
    }

    pub(super) fn malformed(root_display: String, retry_available: bool) -> Self {
        Self::error(
            root_display,
            LegacyPreviewErrorKind::Malformed,
            retry_available,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum LegacyPreviewView {
    Idle,
    Running { root_display: String },
    Outcome(LegacyPreviewOutcomeView),
}

impl LegacyPreviewView {
    pub(super) fn running(root_display: String) -> Self {
        Self::Running { root_display }
    }

    pub(super) fn root_display(&self) -> String {
        match self {
            Self::Idle => String::new(),
            Self::Running { root_display } => root_display.clone(),
            Self::Outcome(outcome) => outcome.root_display.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LegacyPreviewEntryRow {
    pub(super) index: usize,
    pub(super) key: String,
    pub(super) name: String,
    pub(super) kind_text: &'static str,
    pub(super) size_text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LegacyPreviewSummaryTexts {
    pub(super) count: String,
    pub(super) types: String,
    pub(super) size: String,
    pub(super) show_empty: bool,
    pub(super) show_truncated: bool,
    pub(super) show_symlink_note: bool,
    pub(super) show_special_note: bool,
    pub(super) entries: Vec<LegacyPreviewEntryRow>,
}

pub(super) fn kind_text(kind: RootInventoryEntryKind) -> &'static str {
    match kind {
        RootInventoryEntryKind::Directory => "directory",
        RootInventoryEntryKind::RegularFile => "regular file",
        RootInventoryEntryKind::Symlink => "symlink (not followed)",
        RootInventoryEntryKind::Fifo => "FIFO (not opened)",
        RootInventoryEntryKind::Socket => "socket (not opened)",
        RootInventoryEntryKind::BlockDevice => "block device (not opened)",
        RootInventoryEntryKind::CharacterDevice => "character device (not opened)",
        RootInventoryEntryKind::Unknown => "unknown type (not opened)",
    }
}

fn entry_size_text(kind: RootInventoryEntryKind, size_bytes: Option<u64>) -> String {
    match (kind, size_bytes) {
        (RootInventoryEntryKind::RegularFile, Some(size)) => {
            format!("Size: {size} bytes (metadata only; contents not read)")
        }
        _ => "Size: not shown".to_owned(),
    }
}

/// Build every bounded presentation string from an already-validated summary.
pub(super) fn summary_texts(summary: &LegacyInventorySummary) -> LegacyPreviewSummaryTexts {
    let truncated = summary.truncated().is_some();
    let count = if truncated {
        format!(
            "Top-level entries listed: {} (truncated; more entries may exist)",
            summary.entry_count()
        )
    } else {
        format!("Top-level entries listed: {}", summary.entry_count())
    };
    let counts = summary.type_counts();
    let types = format!(
        "Listed types: directories {}, regular files {}, symlinks {}, FIFOs {}, sockets {}, block devices {}, character devices {}, unknown {}",
        counts.directories(),
        counts.regular_files(),
        counts.symlinks(),
        counts.fifos(),
        counts.sockets(),
        counts.block_devices(),
        counts.character_devices(),
        counts.unknown(),
    );
    let size = match summary.size_total() {
        RootInventorySizeTotal::Overflow => SIZE_OVERFLOW_TEXT.to_owned(),
        RootInventorySizeTotal::Known(bytes) if truncated => format!(
            "Listed regular-file sizes (metadata only; contents not read; partial): {bytes} bytes"
        ),
        RootInventorySizeTotal::Known(bytes) => {
            format!("Listed regular-file sizes (metadata only; contents not read): {bytes} bytes")
        }
    };
    let show_empty = !truncated && summary.entry_count() == 0;
    let show_symlink_note = counts.symlinks() > 0;
    let show_special_note = counts.fifos() > 0
        || counts.sockets() > 0
        || counts.block_devices() > 0
        || counts.character_devices() > 0
        || counts.unknown() > 0;
    let entries = summary
        .entries()
        .iter()
        .enumerate()
        .map(|(index, entry)| LegacyPreviewEntryRow {
            index,
            key: format!("{index}:{}", entry.display_name()),
            name: entry.display_name().to_owned(),
            kind_text: kind_text(entry.kind()),
            size_text: entry_size_text(entry.kind(), entry.size_bytes()),
        })
        .collect();
    LegacyPreviewSummaryTexts {
        count,
        types,
        size,
        show_empty,
        show_truncated: truncated,
        show_symlink_note,
        show_special_note,
        entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::startup_migration::legacy_preview::build_legacy_inventory_snapshot;
    use nekooffice_migration::preflight::{MIGRATION_MARKER_ID, Preflight};
    use nekooffice_migration::{
        CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID,
        StartupEnvironment, plan_from_environment,
    };

    #[test]
    fn busy_and_stale_messages_and_boundary_use_revision_v2_copy() {
        let suffix = " No entries or file contents were created, modified, or migrated.";
        assert_eq!(
            LegacyPreviewErrorKind::Busy.message(),
            format!(
                "The previous read-only operation is still finishing; retry after it returns.{suffix}"
            )
        );
        assert_eq!(
            LegacyPreviewErrorKind::Stale.message(),
            format!(
                "The checked data locations are no longer current; re-run Check data locations.{suffix}"
            )
        );
        assert_eq!(
            BOUNDARY_TEXT,
            "No entries or file contents are copied, created, modified, or migrated; filesystem access-time metadata may still be updated."
        );
    }

    #[test]
    fn snapshot_requires_complete_unique_legacy_only_with_nonzero_generation_and_epoch() {
        let plan = plan_from_environment(StartupEnvironment {
            xdg_data_home: Some("/tmp/nko118-snapshot".into()),
            home: None,
        });
        let preflight = Preflight::from_plan(&plan).expect("valid plan");
        let outcome = |id, status| CandidateOutcome { id, status };
        let good = vec![
            outcome(NEKOFFICE_CANDIDATE_ID, CandidateStatus::Absent),
            outcome(LEGACY_CANDIDATE_ID, CandidateStatus::PresentUnverified),
            outcome(MIGRATION_MARKER_ID, CandidateStatus::Absent),
        ];
        assert!(build_legacy_inventory_snapshot(&preflight, &good, 1, 1).is_some());
        assert!(build_legacy_inventory_snapshot(&preflight, &good, 0, 1).is_none());
        assert!(build_legacy_inventory_snapshot(&preflight, &good, 1, 0).is_none());
        for statuses in [
            [
                CandidateStatus::PresentUnverified,
                CandidateStatus::PresentUnverified,
                CandidateStatus::Absent,
            ],
            [
                CandidateStatus::PresentUnverified,
                CandidateStatus::Absent,
                CandidateStatus::Absent,
            ],
            [
                CandidateStatus::Absent,
                CandidateStatus::Absent,
                CandidateStatus::Absent,
            ],
            [
                CandidateStatus::Absent,
                CandidateStatus::Absent,
                CandidateStatus::PresentUnverified,
            ],
            [
                CandidateStatus::Failed("denied".to_owned()),
                CandidateStatus::PresentUnverified,
                CandidateStatus::Absent,
            ],
        ] {
            let variant: Vec<_> = good
                .iter()
                .zip(statuses)
                .map(|(outcome, status)| CandidateOutcome {
                    id: outcome.id,
                    status,
                })
                .collect();
            assert!(build_legacy_inventory_snapshot(&preflight, &variant, 1, 1).is_none());
        }
        let mut extra = good.clone();
        extra.push(good[0].clone());
        let bad_collections = [
            vec![good[0].clone(), good[1].clone(), good[1].clone()],
            good[..2].to_vec(),
            extra,
            vec![good[1].clone(), good[0].clone(), good[2].clone()],
        ];
        for variant in bad_collections {
            assert!(build_legacy_inventory_snapshot(&preflight, &variant, 1, 1).is_none());
        }
    }
}
