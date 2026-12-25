//! Stable wire keys for startup migration surfaces, split from message keys.

use crate::message_id::MessageId;

pub(super) fn startup_migration_key(id: MessageId) -> Option<&'static str> {
    id.startup_migration_key_inner()
}

impl MessageId {
    fn startup_migration_key_inner(self) -> Option<&'static str> {
        Some(match self {
            Self::DataLocationCheckNote => "data_location.check.note",
            Self::DataLocationStatusChecking => "data_location.status.checking",
            Self::DataLocationStatusAbsent => "data_location.status.absent",
            Self::DataLocationStatusPresentUnverified => "data_location.status.present_unverified",
            Self::DataLocationStatusFailed => "data_location.status.failed",
            Self::DataLocationPreviewLegacy => "data_location.action.preview_legacy",
            Self::DataLocationReviewIntent => "data_location.action.review_intent",
            Self::DataLocationRetry => "data_location.action.retry",
            Self::DataLocationCancel => "data_location.action.cancel",
            Self::StartupCreateEmptyEntry => "startup.entry.create_empty",
            Self::StartupObserveExistingEntry => "startup.entry.observe_existing",
            Self::StartupConfirm => "startup.action.confirm",
            Self::StartupRetryCheck => "startup.action.retry_check",
            Self::StartupCancelCheck => "startup.action.cancel_check",
            Self::StartupCreateTitle => "startup.create.title",
            Self::StartupCreateNote => "startup.create.note",
            Self::StartupCreateSingleTarget => "startup.create.single_target",
            Self::StartupCreateImpact => "startup.create.impact",
            Self::StartupCreateBoundary => "startup.create.boundary",
            Self::StartupCreateRunningTitle => "startup.create.running_title",
            Self::StartupCreateRunningMessage => "startup.create.running_message",
            Self::StartupCreateCancelRequested => "startup.create.cancel_requested",
            Self::StartupCreateResultBoundary => "startup.create.result_boundary",
            Self::StartupObserveTitle => "startup.observe.title",
            Self::StartupObserveRunningMessage => "startup.observe.running_message",
            Self::StartupObserveBoundary => "startup.observe.boundary",
            Self::StartupKindSuccess => "startup.kind.success",
            Self::StartupKindNoChange => "startup.kind.no_change",
            Self::StartupKindAlreadyPresent => "startup.kind.already_present",
            Self::StartupKindMayHaveChanged => "startup.kind.may_have_changed",
            Self::StartupKindUncertain => "startup.kind.uncertain",
            Self::StartupKindFailed => "startup.kind.failed",
            Self::StartupKindStale => "startup.kind.stale",
            Self::StartupKindBusy => "startup.kind.busy",
            Self::StartupKindRejected => "startup.kind.rejected",
            Self::StartupKindObserved => "startup.kind.observed",
            Self::VerifiedCreateEntry => "verified.entry.create",
            Self::VerifiedVerifyEntry => "verified.entry.verify",
            Self::VerifiedConfirmCreateTitle => "verified.confirm.create_title",
            Self::VerifiedConfirmVerifyTitle => "verified.confirm.verify_title",
            Self::VerifiedConfirmCreateImpact => "verified.confirm.create_impact",
            Self::VerifiedConfirmVerifyImpact => "verified.confirm.verify_impact",
            Self::VerifiedActionCreateAndUse => "verified.action.create_and_use",
            Self::VerifiedActionVerifyAndUse => "verified.action.verify_and_use",
            Self::VerifiedRunningTitle => "verified.running.title",
            Self::VerifiedRunningMessage => "verified.running.message",
            Self::VerifiedRunningCancelRequested => "verified.running.cancel_requested",
            Self::VerifiedReadyStatus => "verified.ready.status",
            Self::VerifiedInvalidStatus => "verified.invalid.status",
            Self::VerifiedRecheck => "verified.action.recheck",
            Self::StartupKindAuthorized => "startup.kind.authorized",
            Self::StartupKindRefused => "startup.kind.refused",
            Self::StartupKindIndeterminate => "startup.kind.indeterminate",
            Self::StartupKindCancelled => "startup.kind.cancelled",
            Self::StartupPendingCount => "startup.pending.count",
            Self::StartupPendingRejectedCount => "startup.pending.rejected_count",
            Self::StartupPendingFirstId => "startup.pending.first_id",
            Self::StartupPendingNotOpened => "startup.pending.not_opened",
            Self::StartupPendingRootUnverified => "startup.pending.root_unverified",
            Self::StartupPendingNotKept => "startup.pending.not_kept",
            Self::StartupPendingCancelFirst => "startup.pending.cancel_first",
            Self::MigrationIntentAction => "migration_intent.action.record",
            Self::MigrationIntentConfirmTitle => "migration_intent.confirm.title",
            Self::MigrationIntentConfirmNote => "migration_intent.confirm.note",
            Self::MigrationIntentTargetLabel => "migration_intent.confirm.target_label",
            Self::MigrationIntentMarkerLabel => "migration_intent.confirm.marker_label",
            Self::MigrationIntentImpact => "migration_intent.confirm.impact",
            Self::MigrationIntentConfirmAction => "migration_intent.action.record_intent",
            Self::MigrationIntentRunningTitle => "migration_intent.running.title",
            Self::MigrationIntentRunningMessage => "migration_intent.running.message",
            Self::MigrationIntentRunningCancelRequested => {
                "migration_intent.running.cancel_requested"
            }
            Self::MigrationIntentOutcomeRecorded => "migration_intent.outcome.recorded",
            Self::MigrationIntentOutcomeAlreadyRecorded => {
                "migration_intent.outcome.already_recorded"
            }
            Self::MigrationIntentOutcomeNotConfirmed => "migration_intent.outcome.not_confirmed",
            Self::MigrationIntentOutcomeNotRecorded => "migration_intent.outcome.not_recorded",
            Self::LegacyPreviewTitle => "legacy_preview.title",
            Self::LegacyPreviewNote => "legacy_preview.note",
            Self::LegacyPreviewBoundary => "legacy_preview.boundary",
            Self::LegacyPreviewRunningMessage => "legacy_preview.running.message",
            Self::LegacyPreviewEmpty => "legacy_preview.empty",
            Self::LegacyPreviewTruncated => "legacy_preview.truncated",
            Self::LegacyPreviewSymlinkNote => "legacy_preview.symlink_note",
            Self::LegacyPreviewSpecialNote => "legacy_preview.special_note",
            Self::LegacyPreviewSizeOverflow => "legacy_preview.size_overflow",
            Self::LegacyPreviewCount => "legacy_preview.count",
            Self::LegacyPreviewCountTruncated => "legacy_preview.count_truncated",
            Self::LegacyPreviewTypes => "legacy_preview.types",
            Self::LegacyPreviewSize => "legacy_preview.size",
            Self::LegacyPreviewSizePartial => "legacy_preview.size_partial",
            Self::LegacyPreviewEntryKindDirectory => "legacy_preview.entry_kind.directory",
            Self::LegacyPreviewEntryKindRegularFile => "legacy_preview.entry_kind.regular_file",
            Self::LegacyPreviewEntryKindSymlink => "legacy_preview.entry_kind.symlink",
            Self::LegacyPreviewEntryKindFifo => "legacy_preview.entry_kind.fifo",
            Self::LegacyPreviewEntryKindSocket => "legacy_preview.entry_kind.socket",
            Self::LegacyPreviewEntryKindBlockDevice => "legacy_preview.entry_kind.block_device",
            Self::LegacyPreviewEntryKindCharacterDevice => {
                "legacy_preview.entry_kind.character_device"
            }
            Self::LegacyPreviewEntryKindUnknown => "legacy_preview.entry_kind.unknown",
            Self::LegacyPreviewEntrySize => "legacy_preview.entry_size",
            Self::LegacyPreviewEntrySizeNotShown => "legacy_preview.entry_size_not_shown",
            Self::ReconciliationTitle => "reconciliation.title",
            Self::ReconciliationNote => "reconciliation.note",
            Self::ReconciliationCurrentSourceLabel => "reconciliation.current_source_label",
            Self::ReconciliationCurrentTargetLabel => "reconciliation.current_target_label",
            Self::ReconciliationMarkerLabel => "reconciliation.marker_label",
            Self::ReconciliationRunningMessage => "reconciliation.running.message",
            Self::ReconciliationRecordSourceLabel => "reconciliation.record_source_label",
            Self::ReconciliationRecordTargetLabel => "reconciliation.record_target_label",
            Self::ReconciliationRecordFormat => "reconciliation.record_format",
            Self::ReconciliationRecordConfirmation => "reconciliation.record_confirmation",
            Self::ReconciliationCopyReview => "reconciliation.action.copy_report",
            Self::StartupLegacyFolderUnverified => "startup.label.legacy_folder_unverified",
            Self::StartupRunningNoteWrite => "startup.running_note.write",
            Self::StartupRunningNoteRead => "startup.running_note.read",
            Self::DataLocationSummaryChecking => "data_location.summary.checking",
            Self::DataLocationSummaryIndeterminate => "data_location.summary.indeterminate",
            Self::DataLocationSummaryReconciliationRequired => {
                "data_location.summary.reconciliation_required"
            }
            Self::DataLocationSummaryConflictCheckRequired => {
                "data_location.summary.conflict_check_required"
            }
            Self::DataLocationSummaryNewLocationNeedsVerification => {
                "data_location.summary.new_location_needs_verification"
            }
            Self::DataLocationSummaryLegacyLocationNeedsMigrationReview => {
                "data_location.summary.legacy_location_needs_migration_review"
            }
            Self::DataLocationSummaryCheckedTargetsAbsent => {
                "data_location.summary.checked_targets_absent"
            }
            Self::DataLocationRowConfiguration => "data_location.row.configuration",
            Self::DataLocationRowNekoOffice => "data_location.row.nekooffice",
            Self::DataLocationRowLegacy => "data_location.row.legacy",
            Self::DataLocationRowMigrationMarker => "data_location.row.migration_marker",
            Self::DataLocationCopyReport => "data_location.action.copy_report",
            Self::DataLocationCopyPending => "data_location.copy.pending",
            Self::DataLocationCopyStatusWritten => "data_location.copy.status.written",
            Self::DataLocationCopyStatusRequested => "data_location.copy.status.requested",
            Self::DataLocationCopyErrorClipboardRefused => {
                "data_location.copy.error.clipboard_refused"
            }
            Self::DataLocationCopyErrorTicketExhausted => {
                "data_location.copy.error.ticket_exhausted"
            }
            Self::DataLocationCopyErrorNoReport => "data_location.copy.error.no_report",
            _ => return None,
        })
    }
}
