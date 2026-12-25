//! Typed argument schemas and plural flags for messages.

use crate::message_id::MessageId;

impl MessageId {
    pub fn argument_names(self) -> &'static [&'static str] {
        match self {
            Self::LanguageUnknownOption | Self::LanguageOtherOption => &["tag"],
            Self::NoteTabCloseLabel | Self::NoteCloseTabTitle | Self::NoteCloseWindowTitle => {
                &["display", "title"]
            }
            Self::ThemeUnavailableWarning => &["id"],
            Self::SelectionCount => &["count"],
            Self::FontCheckingFamily
            | Self::FontCjkAppliedFamily
            | Self::FontUsingSelected
            | Self::FontUsingDefault
            | Self::FontFallbackPlatform => &["family"],
            Self::FontFallbackBundled => &["family", "fallback"],
            Self::TrashMoveConfirmTitle
            | Self::TrashDirtyTitle
            | Self::TrashCheckingTitle
            | Self::TrashRestoreOccupied
            | Self::TrashDeleteTitle
            | Self::TrashDeleteFailed
            | Self::TrashDeleteSuccess
            | Self::TrashRestoreSuccess
            | Self::TrashQuarantine => &["name"],
            Self::TrashMoveConfirmDescription => &["vault"],
            Self::TrashNeedsAttentionReason => &["reason"],
            Self::TrashRowBytes => &["size"],
            Self::TrashRowDeletedAt => &["time"],
            Self::StartupPendingCount | Self::StartupPendingRejectedCount => &["count"],
            Self::StartupPendingFirstId => &["id"],
            Self::ReconciliationRecordFormat => &["format"],
            Self::ReconciliationRecordConfirmation => &["version"],
            Self::LegacyPreviewCount | Self::LegacyPreviewCountTruncated => &["count"],
            Self::LegacyPreviewTypes => &[
                "directories",
                "regular_files",
                "symlinks",
                "fifos",
                "sockets",
                "block_devices",
                "character_devices",
                "unknown",
            ],
            Self::LegacyPreviewSize
            | Self::LegacyPreviewSizePartial
            | Self::LegacyPreviewEntrySize => &["bytes"],
            Self::NoteSearchCount => &["count"],
            Self::NoteSearchTruncated => &["limit", "total"],
            Self::NoteSearchPositionLine => &["line"],
            Self::NoteSearchResultAccessible => &["display", "title", "position", "snippet"],
            Self::NoteRevision => &["revision"],
            Self::NoteSaveHistoryVersionRow => &["sequence", "bytes", "captured_at_ms"],
            _ => &[],
        }
    }

    pub fn argument_name(self) -> Option<&'static str> {
        self.argument_names().first().copied()
    }

    pub fn plural(self) -> bool {
        self == Self::SelectionCount || self == Self::NoteSearchCount
    }
}
