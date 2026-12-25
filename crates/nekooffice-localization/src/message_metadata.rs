//! Typed argument schemas, plural flags and criticality rules for messages.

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

    pub fn critical(self) -> bool {
        !matches!(
            self,
            Self::SettingsTitle
                | Self::LanguageRefreshHint
                | Self::StatusRootUnavailable
                | Self::StatusLoading
                | Self::StatusDefault
                | Self::StatusLoaded
                | Self::StatusSavingColor
                | Self::StatusSavingLocale
                | Self::StatusSavedColor
                | Self::StatusSavedLocale
                | Self::StatusFailedColor
                | Self::StatusFailedLocale
                | Self::StatusUncertain
                | Self::StatusCorrupt
                | Self::StatusUnsupported
                | Self::StatusUnreadable
                | Self::StatusRootUnsafe
                | Self::StatusRootInvalid
                | Self::ReadOnlyScope
                | Self::ThemeUnavailableWarning
                | Self::SystemColorUnknownInitialWarning
                | Self::SystemColorUnknownKeepingLastWarning
                | Self::MotionUnknownWarning
                | Self::SubscriptionUnavailableWarning
                | Self::TokenFallbackWarning
                | Self::SelectionCount
                | Self::TrashOpen
                | Self::TrashPanelTitle
                | Self::TrashMoveOpen
                | Self::TrashMoveConfirm
                | Self::TrashCancel
                | Self::TrashSaveAndMove
                | Self::TrashDiscardAndMove
                | Self::TrashSaveFailed
                | Self::TrashMoving
                | Self::TrashSourceChanged
                | Self::TrashRestoreUnavailable
                | Self::TrashDeleteDescription
                | Self::TrashDeleteConfirm
                | Self::TrashEmptyTitle
                | Self::TrashEmptyDescription
                | Self::TrashNeedsAttentionGeneric
                | Self::TrashRestoreLabel
                | Self::TrashLoading
                | Self::TrashConfirmScope
                | Self::TrashMoveUnavailableOutsideRoot
                | Self::TrashMoveFailedNothingChanged
                | Self::TrashMoveRootChanged
                | Self::TrashRestoreFailed
                | Self::TrashListFailed
                | Self::TrashMoveNeedsAttention
                | Self::TrashRestoreNeedsAttention
                | Self::TrashDeleteNeedsAttention
                | Self::TrashBusy
                | Self::TrashChangedBeforeMove
                | Self::TrashMovedNotice
                | Self::TrashTabKept
                | Self::TrashDeleteFailedGeneric
                | Self::TrashUnreadableEntryName
                | Self::TrashCheckingRestore
                | Self::TrashMoveConfirmTitle
                | Self::TrashDirtyTitle
                | Self::TrashCheckingTitle
                | Self::TrashRestoreOccupied
                | Self::TrashDeleteTitle
                | Self::TrashDeleteFailed
                | Self::TrashDeleteSuccess
                | Self::TrashRestoreSuccess
                | Self::TrashQuarantine
                | Self::TrashMoveConfirmDescription
                | Self::TrashNeedsAttentionReason
                | Self::TrashRowBytes
                | Self::TrashRowDeletedAt
                | Self::HomeNewMd
                | Self::HomeNewMdx
                | Self::HomeNewLatex
                | Self::HomeOpenLatex
                | Self::TexTabTitle
                | Self::TexEditorLabel
                | Self::TexSourceBadge
                | Self::TexUndo
                | Self::TexRedo
                | Self::TexOpenPending
                | Self::TexOpenCancelled
                | Self::TexOpenNotTex
                | Self::TexOpenTooLarge
                | Self::TexOpenInvalidText
                | Self::TexOpenUnreadable
                | Self::TexOpenStateChanged
                | Self::TexOpenExhausted
                | Self::TexSave
                | Self::TexSavePending
                | Self::TexSaveRunning
                | Self::TexSaveSaved
                | Self::TexSaveStillDirty
                | Self::TexSaveCancelled
                | Self::TexSaveExists
                | Self::TexSaveNotCreated
                | Self::TexSaveNotTex
                | Self::TexSaveUnknown
                | Self::TexSaveBound
                | Self::TexSaveBlocked
                | Self::TexSaveNotStarted
                | Self::TexSaveStale
                | Self::TexSaveBoundAction
                | Self::TexSaveReplaced
                | Self::TexSaveReplaceCancelled
                | Self::TexSaveReplaceUnknown
                | Self::TexSaveReplaceNotStarted
                | Self::TexSaveReplaceStale
                | Self::TexSaveReplacedStale
                | Self::TexSaveNoBaseline
                | Self::TexSaveChanged
                | Self::TexSaveMissing
                | Self::TexSaveUnsafe
                | Self::TexSavePermission
                | Self::TexSaveReplaceFailed
                | Self::TexSaveTooLarge
                | Self::TexCopyAction
                | Self::TexCopyPending
                | Self::TexCopyRunning
                | Self::TexCopySaved
                | Self::TexCopyCancelled
                | Self::TexCopyNotCreated
                | Self::TexCopyUnknown
                | Self::TexCopyNotStarted
                | Self::TexOutlineToggle
                | Self::TexOutlineEmpty
                | Self::TexOutlineTruncated
                | Self::HomeOpenDiskFile
                | Self::NoteStatusClean
                | Self::NoteStatusDirty
                | Self::NoteStatusCleanSaved
                | Self::NoteStatusDirtySaved
                | Self::NoteStatusComposing
                | Self::NoteStatusReconciling
                | Self::NoteTabCloseLabel
                | Self::NoteCloseSaveDisabled
                | Self::NoteCloseSaveCopy
                | Self::NoteCloseDiscard
                | Self::NoteCloseCancel
                | Self::HomeCheckDataLocations
                | Self::DataLocationCheckNote
                | Self::DataLocationStatusChecking
                | Self::DataLocationStatusAbsent
                | Self::DataLocationStatusPresentUnverified
                | Self::DataLocationStatusFailed
                | Self::DataLocationPreviewLegacy
                | Self::DataLocationReviewIntent
                | Self::DataLocationRetry
                | Self::DataLocationCancel
                | Self::StartupCreateEmptyEntry
                | Self::StartupObserveExistingEntry
                | Self::StartupConfirm
                | Self::StartupRetryCheck
                | Self::StartupCancelCheck
                | Self::StartupCreateTitle
                | Self::StartupCreateNote
                | Self::StartupCreateSingleTarget
                | Self::StartupCreateImpact
                | Self::StartupCreateBoundary
                | Self::StartupCreateRunningTitle
                | Self::StartupCreateRunningMessage
                | Self::StartupCreateCancelRequested
                | Self::StartupCreateResultBoundary
                | Self::StartupObserveTitle
                | Self::StartupObserveRunningMessage
                | Self::StartupObserveBoundary
                | Self::StartupKindSuccess
                | Self::StartupKindNoChange
                | Self::StartupKindAlreadyPresent
                | Self::StartupKindMayHaveChanged
                | Self::StartupKindUncertain
                | Self::StartupKindFailed
                | Self::StartupKindStale
                | Self::StartupKindBusy
                | Self::StartupKindRejected
                | Self::StartupKindObserved
                | Self::VerifiedCreateEntry
                | Self::VerifiedVerifyEntry
                | Self::VerifiedConfirmCreateTitle
                | Self::VerifiedConfirmVerifyTitle
                | Self::VerifiedConfirmCreateImpact
                | Self::VerifiedConfirmVerifyImpact
                | Self::VerifiedActionCreateAndUse
                | Self::VerifiedActionVerifyAndUse
                | Self::VerifiedRunningTitle
                | Self::VerifiedRunningMessage
                | Self::VerifiedRunningCancelRequested
                | Self::VerifiedReadyStatus
                | Self::VerifiedInvalidStatus
                | Self::VerifiedRecheck
                | Self::StartupKindAuthorized
                | Self::StartupKindRefused
                | Self::StartupKindIndeterminate
                | Self::StartupKindCancelled
                | Self::StartupPendingCount
                | Self::StartupPendingRejectedCount
                | Self::StartupPendingFirstId
                | Self::StartupPendingNotOpened
                | Self::StartupPendingRootUnverified
                | Self::StartupPendingNotKept
                | Self::StartupPendingCancelFirst
                | Self::MigrationIntentAction
                | Self::MigrationIntentConfirmTitle
                | Self::MigrationIntentConfirmNote
                | Self::MigrationIntentTargetLabel
                | Self::MigrationIntentMarkerLabel
                | Self::MigrationIntentImpact
                | Self::MigrationIntentConfirmAction
                | Self::MigrationIntentRunningTitle
                | Self::MigrationIntentRunningMessage
                | Self::MigrationIntentRunningCancelRequested
                | Self::MigrationIntentOutcomeRecorded
                | Self::MigrationIntentOutcomeAlreadyRecorded
                | Self::MigrationIntentOutcomeNotConfirmed
                | Self::MigrationIntentOutcomeNotRecorded
                | Self::LegacyPreviewTitle
                | Self::LegacyPreviewNote
                | Self::LegacyPreviewBoundary
                | Self::LegacyPreviewRunningMessage
                | Self::LegacyPreviewEmpty
                | Self::LegacyPreviewTruncated
                | Self::LegacyPreviewSymlinkNote
                | Self::LegacyPreviewSpecialNote
                | Self::LegacyPreviewSizeOverflow
                | Self::ReconciliationTitle
                | Self::ReconciliationNote
                | Self::ReconciliationCurrentSourceLabel
                | Self::ReconciliationCurrentTargetLabel
                | Self::ReconciliationMarkerLabel
                | Self::ReconciliationRunningMessage
                | Self::ReconciliationRecordSourceLabel
                | Self::ReconciliationRecordTargetLabel
                | Self::ReconciliationRecordFormat
                | Self::ReconciliationRecordConfirmation
                | Self::ReconciliationCopyReview
                | Self::StartupLegacyFolderUnverified
                | Self::StartupRunningNoteWrite
                | Self::StartupRunningNoteRead
                | Self::NoteSearchLabel
                | Self::NoteSearchPlaceholder
                | Self::NoteSearchClear
                | Self::NoteSearchNoTabs
                | Self::NoteSearchEmptyQuery
                | Self::NoteSearchNoResults
                | Self::NoteSearchCount
                | Self::NoteSearchTruncated
                | Self::NoteSearchPositionTitle
                | Self::NoteSearchPositionLine
                | Self::NoteSearchResultAccessible
                | Self::NotePaletteLabel
                | Self::NotePaletteInputLabel
                | Self::NotePalettePlaceholder
                | Self::NotePaletteNoCommands
                | Self::NotePaletteNoMatches
                | Self::NotePaletteStale
                | Self::NoteCommandNewMd
                | Self::NoteCommandSave
                | Self::NoteCommandCloseTab
                | Self::NoteCommandSearchTabs
                | Self::NoteHomeMarkdownNotice
                | Self::NoteTemplatesNotice
                | Self::NoteOpenMemoryLabel
                | Self::NoteOpenPending
                | Self::NoteOpenCancelled
                | Self::NoteOpenReading
                | Self::NoteNewFailed
                | Self::NoteOpenedCopyNotice
                | Self::NoteOpenedDiskNotice
                | Self::NoteEditorLabel
                | Self::NoteEditorPlaceholder
                | Self::NoteMemorySourceTitle
                | Self::NoteDocumentSourceTitle
                | Self::NoteEditRejected
                | Self::NoteRevision
                | Self::NoteUntitledMd
                | Self::NoteUntitledMdx
                | Self::NoteInputPending
                | Self::NoteOpenTooLargeMemory
                | Self::NoteOpenNotMarkdown
                | Self::NoteOpenInvalidText
                | Self::NoteOpenUnreadable
                | Self::NoteOpenStateChanged
                | Self::NoteOpenTicketExhausted
                | Self::NoteOpenSequenceExhausted
                | Self::NoteDiskDialogUnavailable
                | Self::NoteDiskPathInvalid
                | Self::NoteDiskTooLarge
                | Self::NoteDiskMissing
                | Self::NoteDiskUnsafe
                | Self::NoteDiskUnsafePath
                | Self::NoteDiskParentMissing
                | Self::NoteDiskParentNotDirectory
                | Self::NoteDiskPermission
                | Self::NoteDiskUnsupported
                | Self::NoteDiskChanged
                | Self::NoteDiskSequenceExhausted
                | Self::NoteDiskBusy
                | Self::NoteDiskFormatConflict
                | Self::NoteDiskWorkerPanic
                | Self::NoteSaveCopyAction
                | Self::NoteSaveCopyPending
                | Self::NoteSaveCopyRunning
                | Self::NoteCopySaved
                | Self::NoteCopySavedPromptSingle
                | Self::NoteCopySavedPromptWindow
                | Self::NoteCopyCancelled
                | Self::NoteCopyDialogUnavailable
                | Self::NoteCopyPathInvalid
                | Self::NoteCopyExtension
                | Self::NoteCopyTooLarge
                | Self::NoteCopyTargetExists
                | Self::NoteCopyTargetConflict
                | Self::NoteCopyParentMissing
                | Self::NoteCopyParentNotDirectory
                | Self::NoteCopySymlink
                | Self::NoteCopyPermission
                | Self::NoteCopyUnsupported
                | Self::NoteCopyOsError
                | Self::NoteCopyCancelledPrePublish
                | Self::NoteCopyNotPublished
                | Self::NoteCopyUnconfirmed
                | Self::NoteCopyStateChanged
                | Self::NoteCopyBusy
                | Self::NoteCopyTicketExhausted
                | Self::NoteCopyWorkerPanic
                | Self::NoteUndo
                | Self::NoteRedo
                | Self::NoteHistoryRevisionExhausted
                | Self::NoteRenameAction
                | Self::NoteRenameInputLabel
                | Self::NoteRenameConfirm
                | Self::NoteRenameEmpty
                | Self::NoteRenameTooLong
                | Self::NoteRenameTabMissing
                | Self::NoteSaveAction
                | Self::NoteSaveReasonPrompt
                | Self::NoteSaveReasonOpenPending
                | Self::NoteSaveReasonCopyPending
                | Self::NoteSaveReasonSavePending
                | Self::NoteSaveReasonRestorePending
                | Self::NoteSaveReasonLeaseBusy
                | Self::NoteSaveReasonReconciling
                | Self::NoteSaveReasonClean
                | Self::NoteSaveNoBaseline
                | Self::NoteSavePending
                | Self::NoteSaveRunning
                | Self::NoteSaveSaved
                | Self::NoteSaveStillDirty
                | Self::NoteSaveCancelled
                | Self::NoteSaveFormatMismatch
                | Self::NoteSaveTooLarge
                | Self::NoteSaveOsError
                | Self::NoteSaveCancelledPrePublish
                | Self::NoteSaveNotPublished
                | Self::NoteSaveStateChanged
                | Self::NoteSaveBusy
                | Self::NoteSaveTicketExhausted
                | Self::NoteSaveStartFailed
                | Self::NoteSaveUnknown
                | Self::NoteSaveWorkerPanic
                | Self::NoteSaveStaleResult
                | Self::NoteSaveBoundBusy
                | Self::NoteSaveBoundStartFailed
                | Self::NoteReplaceSaved
                | Self::NoteReplaceChanged
                | Self::NoteReplaceMissing
                | Self::NoteReplaceUnsafe
                | Self::NoteReplaceUnsafeMetadata
                | Self::NoteReplaceUnsafeParent
                | Self::NoteReplaceParentMissing
                | Self::NoteReplaceParentNotDirectory
                | Self::NoteReplaceUnsafePath
                | Self::NoteReplacePermission
                | Self::NoteReplaceUnsupported
                | Self::NoteReplaceRecoveryFailed
                | Self::NoteReplaceStageFailed
                | Self::NoteReplaceFailed
                | Self::NoteReplaceTooLarge
                | Self::NoteReplaceTicketExhausted
                | Self::NoteReplaceCancelled
                | Self::NoteReplaceUnknown
                | Self::NoteReplaceWorkerPanic
                | Self::NoteReplaceUnknownNoHistory
                | Self::NoteReplaceStaleResult
                | Self::NoteReplaceReplacedStale
                | Self::NoteReplaceHistoryUnavailable
                | Self::NoteReplaceHistoryTooLarge
                | Self::NoteReplaceHistoryPendingWarning
                | Self::NoteReplacePruneDeferredWarning
                | Self::NoteReplacePreflightUnsafe
                | Self::NoteReplacePreflightPermission
                | Self::NoteReplacePreflightUnsupported
                | Self::NoteReplacePreflightOsError
                | Self::NoteCloseSaveReasonTargetless
                | Self::NoteCloseSaveReasonBound
                | Self::NoteCloseBlockedSaveInFlight
                | Self::NoteCloseBlockedReconcile
                | Self::NoteCloseBlockedChanged
                | Self::NoteCloseBlockedWindowChanged
                | Self::NoteCloseBlockedOther
                | Self::NoteCloseBlockedRestore
                | Self::NoteCloseStale
                | Self::NoteSaveHistoryAction
                | Self::NoteSaveHistoryTitle
                | Self::NoteSaveHistoryDescription
                | Self::NoteSaveHistoryEmpty
                | Self::NoteSaveHistoryLoading
                | Self::NoteSaveHistoryUnavailable
                | Self::NoteSaveHistoryLoadFailed
                | Self::NoteSaveHistoryEarlierPath
                | Self::NoteSaveHistoryConfirm
                | Self::NoteSaveHistoryUnreconciled
                | Self::NoteSaveHistoryProtected
                | Self::NoteSaveHistoryRestore
                | Self::NoteSaveHistoryRestoreConfirm
                | Self::NoteSaveHistoryRestoring
                | Self::NoteSaveHistoryRetry
                | Self::NoteSaveHistoryTicketExhausted
                | Self::NoteSaveHistoryVersionRow
                | Self::NoteSaveHistoryCurrentDocument
                | Self::NoteSaveHistoryRestoreTargetExists
                | Self::NoteSaveHistoryRestoreExpired
                | Self::NoteSaveHistoryRestoreIntegrity
                | Self::NoteSaveHistoryRestoreCancelled
                | Self::NoteSaveHistoryRestoreStale
                | Self::NoteSaveHistoryRestoreCreateFailed
                | Self::NoteSaveHistoryRestoreTooLarge
                | Self::NoteSaveHistoryRestoreDialogFailed
                | Self::NoteSaveHistoryRestoreExtension
                | Self::NoteSaveHistoryRestorePathInvalid
                | Self::NoteSaveHistoryRestoreReadbackMismatch
                | Self::NoteSaveHistoryRestoreReadbackUnverified
                | Self::NoteSaveHistoryRestoreOpenFailed
                | Self::NoteSaveHistoryRestoreBusy
        )
    }
}
