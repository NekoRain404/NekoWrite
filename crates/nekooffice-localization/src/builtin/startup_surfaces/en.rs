use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(MigrationIntentAction, "Record migration intent…"),
        RawMessage::plain(MigrationIntentConfirmTitle, "Record migration intent"),
        RawMessage::plain(
            MigrationIntentConfirmNote,
            "This creates only a pending migration intent marker. No data is copied and no folder is verified, selected, or migrated.",
        ),
        RawMessage::plain(MigrationIntentTargetLabel, "Proposed location (absent)"),
        RawMessage::plain(
            MigrationIntentMarkerLabel,
            "Pending migration intent marker (absent; to be created)",
        ),
        RawMessage::plain(
            MigrationIntentImpact,
            "Only the pending migration intent marker will be created. No migration data is copied; no folder is verified, selected, or changed; no settings, documents, or services are opened.",
        ),
        RawMessage::plain(MigrationIntentConfirmAction, "Record intent"),
        RawMessage::plain(MigrationIntentRunningTitle, "Recording migration intent"),
        RawMessage::plain(
            MigrationIntentRunningMessage,
            "Creating the pending migration intent marker…",
        ),
        RawMessage::plain(
            MigrationIntentRunningCancelRequested,
            "Cancellation requested; waiting for the intent operation to stop…",
        ),
        RawMessage::plain(MigrationIntentOutcomeRecorded, "Migration intent recorded"),
        RawMessage::plain(
            MigrationIntentOutcomeAlreadyRecorded,
            "Migration intent already recorded",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeNotConfirmed,
            "Migration intent not confirmed",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeNotRecorded,
            "Migration intent not recorded",
        ),
        RawMessage::plain(LegacyPreviewTitle, "Legacy folder preview (read-only)"),
        RawMessage::plain(
            LegacyPreviewNote,
            "Read-only list of top-level entries in the legacy folder. File contents are not read.",
        ),
        RawMessage::plain(
            LegacyPreviewBoundary,
            "No entries or file contents are copied, created, modified, or migrated; filesystem access-time metadata may still be updated.",
        ),
        RawMessage::plain(
            LegacyPreviewRunningMessage,
            "Listing top-level entries (read-only). File contents are not read.",
        ),
        RawMessage::plain(LegacyPreviewEmpty, "No top-level entries were found."),
        RawMessage::plain(
            LegacyPreviewTruncated,
            "Truncated: only a bounded prefix of top-level entries is shown. More entries may exist.",
        ),
        RawMessage::plain(
            LegacyPreviewSymlinkNote,
            "Symlink entries are listed without following them.",
        ),
        RawMessage::plain(
            LegacyPreviewSpecialNote,
            "Special entries are listed from metadata only; they are not opened or read.",
        ),
        RawMessage::plain(
            LegacyPreviewSizeOverflow,
            "Listed regular-file size total is too large to display safely.",
        ),
        RawMessage::plain(LegacyPreviewCount, "Top-level entries listed: {count}"),
        RawMessage::plain(
            LegacyPreviewCountTruncated,
            "Top-level entries listed: {count} (truncated; more entries may exist)",
        ),
        RawMessage::plain(
            LegacyPreviewTypes,
            "Listed types: directories {directories}, regular files {regular_files}, symlinks {symlinks}, FIFOs {fifos}, sockets {sockets}, block devices {block_devices}, character devices {character_devices}, unknown {unknown}",
        ),
        RawMessage::plain(
            LegacyPreviewSize,
            "Listed regular-file sizes (metadata only; contents not read): {bytes} bytes",
        ),
        RawMessage::plain(
            LegacyPreviewSizePartial,
            "Listed regular-file sizes (metadata only; contents not read; partial): {bytes} bytes",
        ),
        RawMessage::plain(LegacyPreviewEntryKindDirectory, "directory"),
        RawMessage::plain(LegacyPreviewEntryKindRegularFile, "regular file"),
        RawMessage::plain(LegacyPreviewEntryKindSymlink, "symlink (not followed)"),
        RawMessage::plain(LegacyPreviewEntryKindFifo, "FIFO (not opened)"),
        RawMessage::plain(LegacyPreviewEntryKindSocket, "socket (not opened)"),
        RawMessage::plain(
            LegacyPreviewEntryKindBlockDevice,
            "block device (not opened)",
        ),
        RawMessage::plain(
            LegacyPreviewEntryKindCharacterDevice,
            "character device (not opened)",
        ),
        RawMessage::plain(LegacyPreviewEntryKindUnknown, "unknown type (not opened)"),
        RawMessage::plain(
            LegacyPreviewEntrySize,
            "Size: {bytes} bytes (metadata only; contents not read)",
        ),
        RawMessage::plain(LegacyPreviewEntrySizeNotShown, "Size: not shown"),
        RawMessage::plain(ReconciliationTitle, "Pending migration intent (read-only)"),
        RawMessage::plain(
            ReconciliationNote,
            "Read-only review of the pending migration intent marker. Nothing is migrated, verified, overwritten, or deleted.",
        ),
        RawMessage::plain(
            ReconciliationCurrentSourceLabel,
            "Current legacy location (unverified)",
        ),
        RawMessage::plain(
            ReconciliationCurrentTargetLabel,
            "Current proposed location",
        ),
        RawMessage::plain(ReconciliationMarkerLabel, "Pending migration intent marker"),
        RawMessage::plain(
            ReconciliationRunningMessage,
            "Reading the pending migration intent marker (read-only)…",
        ),
        RawMessage::plain(ReconciliationRecordSourceLabel, "Recorded legacy source"),
        RawMessage::plain(ReconciliationRecordTargetLabel, "Recorded proposed target"),
        RawMessage::plain(ReconciliationRecordFormat, "Record format: {format}"),
        RawMessage::plain(
            ReconciliationRecordConfirmation,
            "Confirmation version: {version}",
        ),
        RawMessage::plain(ReconciliationCopyReview, "Copy review report"),
        RawMessage::plain(StartupLegacyFolderUnverified, "Legacy folder (unverified)"),
        RawMessage::plain(
            StartupRunningNoteWrite,
            "Closing returns to Home; the write already in progress is not interrupted and its late result is discarded.",
        ),
        RawMessage::plain(
            StartupRunningNoteRead,
            "Closing returns to Home; the read already in progress is not interrupted and its late result is discarded.",
        ),
    ]
}
