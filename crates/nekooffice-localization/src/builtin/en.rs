use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 2] = [
    PluralBranch::new(One, "{count} item selected"),
    PluralBranch::new(Other, "{count} items selected"),
];

pub(super) fn entries() -> Vec<RawMessage> {
    let mut entries = vec![
        RawMessage::plain(SettingsTitle, "Settings"),
        RawMessage::plain(ColorSchemeTitle, "Color scheme"),
        RawMessage::plain(ColorSystem, "System"),
        RawMessage::plain(ColorLight, "Light"),
        RawMessage::plain(ColorDark, "Dark"),
        RawMessage::plain(ThemeTitle, "Theme"),
        RawMessage::plain(ThemeBuiltin, "Built-in"),
        RawMessage::plain(ReducedMotionTitle, "Reduced motion"),
        RawMessage::plain(ReducedMotionOnSystem, "On (system)"),
        RawMessage::plain(ReducedMotionOffSystem, "Off (system)"),
        RawMessage::plain(ReducedMotionUnavailable, "On — system setting unavailable"),
        RawMessage::plain(ReducedMotionLoading, "Loading system motion setting…"),
        RawMessage::plain(
            ThemeUnavailableWarning,
            "Saved theme \"{id}\" is unavailable. Using Built-in. It will be kept until you choose a theme.",
        ),
        RawMessage::plain(
            SystemColorUnknownInitialWarning,
            "System color scheme is unavailable. Using Light for this session.",
        ),
        RawMessage::plain(
            SystemColorUnknownKeepingLastWarning,
            "System color scheme could not be read. Keeping the last known color scheme until it can be read again.",
        ),
        RawMessage::plain(
            MotionUnknownWarning,
            "System reduced-motion setting could not be read; motion is disabled.",
        ),
        RawMessage::plain(
            SubscriptionUnavailableWarning,
            "System changes may not update until this window is focused again.",
        ),
        RawMessage::plain(
            TokenFallbackWarning,
            "Some theme colors were missing; safe fallback colors are in use.",
        ),
        RawMessage::plain(LanguageTitle, "Language"),
        RawMessage::plain(LanguageSystem, "System"),
        RawMessage::plain(LanguageEnglish, "English"),
        RawMessage::plain(LanguageChineseSimplified, "简体中文"),
        RawMessage::plain(LanguageChineseTraditional, "繁體中文"),
        RawMessage::plain(LanguageJapanese, "日本語"),
        RawMessage::plain(LanguageKorean, "한국어"),
        RawMessage::plain(LanguageSpanish, "Español"),
        RawMessage::plain(
            LanguageRefreshHint,
            "System language changes apply only after returning to this window or using Refresh.",
        ),
        RawMessage::plain(LanguageRefresh, "Refresh"),
        RawMessage::plain(LanguageUnknownOption, "Other: {tag} (English fallback)"),
        RawMessage::plain(LanguageOtherOption, "Other: {tag}"),
        RawMessage::plain(SettingsOpen, "Settings…"),
        RawMessage::plain(Retry, "Retry saving"),
        RawMessage::plain(Close, "Close"),
        RawMessage::plain(
            StatusRootUnavailable,
            "Authorize a data folder to change and save appearance settings. Settings are disabled.",
        ),
        RawMessage::plain(StatusLoading, "Loading saved settings…"),
        RawMessage::plain(
            StatusDefault,
            "Using the default appearance settings. Changes will create settings.json.",
        ),
        RawMessage::plain(
            StatusLoaded,
            "Appearance settings loaded from the data folder.",
        ),
        RawMessage::plain(StatusSavingColor, "Saving appearance settings…"),
        RawMessage::plain(StatusSavingLocale, "Saving language…"),
        RawMessage::plain(
            StatusSavedColor,
            "Appearance settings saved to the data folder.",
        ),
        RawMessage::plain(StatusSavedLocale, "Language saved to the data folder."),
        RawMessage::plain(
            StatusFailedColor,
            "Appearance applied for this session, but it was not saved; this write did not change settings.json.",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "Language applied for this session, but it was not saved; this write did not change settings.json.",
        ),
        RawMessage::plain(
            StatusUncertain,
            "The save result is uncertain; appearance settings apply for this session only. The saved file was not changed again.",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json is invalid; it was left unchanged. Using the built-in appearance and system motion rules in this session; settings are read-only.",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json uses an unsupported schema; it was left unchanged. Using the built-in appearance and system motion rules in this session; settings are read-only.",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "settings.json could not be read safely; it was left unchanged. Using the built-in appearance and system motion rules in this session; settings are read-only.",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "The data folder permissions are not safe for settings; settings are disabled and the built-in appearance with system motion rules is used.",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "The data folder authorization is no longer current; the built-in appearance with system motion rules was restored for this session and settings are read-only.",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "Settings are read-only; the built-in appearance with system motion rules is used for this session.",
        ),
        RawMessage::plain(TrashOpen, "Recycle Bin…"),
        RawMessage::plain(TrashPanelTitle, "Recycle Bin"),
        RawMessage::plain(TrashMoveOpen, "Move to Recycle Bin…"),
        RawMessage::plain(TrashMoveConfirm, "Move to Recycle Bin"),
        RawMessage::plain(TrashCancel, "Cancel"),
        RawMessage::plain(TrashSaveAndMove, "Save and Move"),
        RawMessage::plain(TrashDiscardAndMove, "Discard and Move"),
        RawMessage::plain(
            TrashSaveFailed,
            "Couldn’t save. The document was not moved.",
        ),
        RawMessage::plain(TrashMoving, "Moving to Recycle Bin…"),
        RawMessage::plain(
            TrashSourceChanged,
            "This file changed on disk. Nothing was moved. Review it, then try again.",
        ),
        RawMessage::plain(
            TrashRestoreUnavailable,
            "Open the vault that contains this document to restore it.",
        ),
        RawMessage::plain(TrashDeleteDescription, "This cannot be undone."),
        RawMessage::plain(TrashDeleteConfirm, "Delete Permanently"),
        RawMessage::plain(TrashEmptyTitle, "Recycle Bin is empty"),
        RawMessage::plain(
            TrashEmptyDescription,
            "Deleted documents stay here until you delete them permanently.",
        ),
        RawMessage::plain(TrashNeedsAttentionGeneric, "Needs attention"),
        RawMessage::plain(TrashRestoreLabel, "Restore"),
        RawMessage::plain(TrashLoading, "Loading Recycle Bin…"),
        RawMessage::plain(TrashConfirmScope, "this data folder"),
        RawMessage::plain(
            TrashMoveUnavailableOutsideRoot,
            "Move to Recycle Bin is unavailable for files outside the authorized data folder.",
        ),
        RawMessage::plain(
            TrashMoveFailedNothingChanged,
            "Couldn’t move the document to Recycle Bin. Nothing was changed.",
        ),
        RawMessage::plain(
            TrashMoveRootChanged,
            "The authorized data folder changed; nothing was moved.",
        ),
        RawMessage::plain(
            TrashRestoreFailed,
            "Couldn’t restore this document. Nothing was overwritten.",
        ),
        RawMessage::plain(TrashListFailed, "The recycle bin could not be loaded."),
        RawMessage::plain(
            TrashMoveNeedsAttention,
            "Needs attention: the move needs recovery before it can finish.",
        ),
        RawMessage::plain(
            TrashRestoreNeedsAttention,
            "Needs attention: the restore needs recovery before it can finish.",
        ),
        RawMessage::plain(
            TrashDeleteNeedsAttention,
            "Needs attention: the delete needs recovery before it can finish.",
        ),
        RawMessage::plain(
            TrashBusy,
            "A recycle-bin operation is still finishing; try again.",
        ),
        RawMessage::plain(
            TrashChangedBeforeMove,
            "This document changed before it could be moved. Nothing was moved.",
        ),
        RawMessage::plain(TrashMovedNotice, "Moved the document to Recycle Bin."),
        RawMessage::plain(
            TrashTabKept,
            "The document changed while it was being moved; the tab was kept open.",
        ),
        RawMessage::plain(
            TrashDeleteFailedGeneric,
            "Couldn’t delete this document. It is still in Recycle Bin.",
        ),
        RawMessage::plain(TrashUnreadableEntryName, "[unreadable recycle bin entry]"),
        RawMessage::plain(
            TrashCheckingRestore,
            "Checking whether the document was restored…",
        ),
        RawMessage::plain(TrashMoveConfirmTitle, "Move “{name}” to Recycle Bin?"),
        RawMessage::plain(
            TrashDirtyTitle,
            "Save changes before moving “{name}” to Recycle Bin?",
        ),
        RawMessage::plain(TrashCheckingTitle, "Checking whether “{name}” was moved…"),
        RawMessage::plain(
            TrashRestoreOccupied,
            "Can’t restore “{name}” because its original location is occupied. Nothing was overwritten.",
        ),
        RawMessage::plain(TrashDeleteTitle, "Delete “{name}” permanently?"),
        RawMessage::plain(
            TrashDeleteFailed,
            "Couldn’t delete “{name}”. It is still in Recycle Bin.",
        ),
        RawMessage::plain(TrashDeleteSuccess, "Deleted “{name}” permanently."),
        RawMessage::plain(
            TrashRestoreSuccess,
            "Restored “{name}” to its original location.",
        ),
        RawMessage::plain(TrashQuarantine, "Quarantine: {name}"),
        RawMessage::plain(
            TrashMoveConfirmDescription,
            "It will leave {vault} and stay recoverable until you delete it permanently.",
        ),
        RawMessage::plain(TrashNeedsAttentionReason, "Needs attention: {reason}"),
        RawMessage::plain(TrashRowBytes, "{size} bytes"),
        RawMessage::plain(TrashRowDeletedAt, "Deleted {time}"),
        RawMessage::plain(FontsTitle, "Fonts"),
        RawMessage::plain(FontSourceTitle, "Font source"),
        RawMessage::plain(FontSourceBundled, "Bundled"),
        RawMessage::plain(FontSourceSystem, "System"),
        RawMessage::plain(FontCjkTitle, "Default CJK font family"),
        RawMessage::plain(FontLocaleDefault, "Locale default"),
        RawMessage::plain(FontUiRole, "Interface font (preview only)"),
        RawMessage::plain(FontSourceRole, "Source text font (preview only)"),
        RawMessage::plain(FontEditorRole, "Rendered note font (preview only)"),
        RawMessage::plain(FontFollowViewDefault, "Follow view default"),
        RawMessage::plain(FontDefaultOption, "Default"),
        RawMessage::plain(
            FontPreviewOnly,
            "Preview only — these preferences do not change app views yet.",
        ),
        RawMessage::plain(
            FontBundledNotPackaged,
            "Bundled Noto CJK fonts are not packaged in this build.",
        ),
        RawMessage::plain(
            FontBundledCatalogInvalid,
            "Bundled font catalog is invalid and was not installed.",
        ),
        RawMessage::plain(FontMonospaced, "Monospaced"),
        RawMessage::plain(FontProportional, "Proportional"),
        RawMessage::plain(FontUnknown, "Unknown"),
        RawMessage::plain(FontUnverified, "Unverified"),
        RawMessage::plain(FontRefresh, "Refresh"),
        RawMessage::plain(FontRetry, "Retry"),
        RawMessage::plain(FontLoadingSystem, "Loading system fonts…"),
        RawMessage::plain(FontLoadingBundled, "Loading bundled font catalog…"),
        RawMessage::plain(
            FontSystemNotLoaded,
            "System fonts have not been loaded yet.",
        ),
        RawMessage::plain(
            FontCheckingFamily,
            "Checking whether “{family}” is available…",
        ),
        RawMessage::plain(FontVerifyFailed, "System fonts could not be verified."),
        RawMessage::plain(FontScanFailed, "System fonts could not be read."),
        RawMessage::plain(
            FontScanFailedKeeping,
            "System fonts could not be read. Keeping the last verified list.",
        ),
        RawMessage::plain(FontNoSystemFonts, "No system fonts were found."),
        RawMessage::plain(
            FontPreviewUnavailable,
            "Font preview unavailable for this platform.",
        ),
        RawMessage::plain(FontCjkAppliedFamily, "Default CJK font family: {family}"),
        RawMessage::plain(
            FontCjkAppliedPlatform,
            "Default CJK font family: platform default",
        ),
        RawMessage::plain(FontUsingSelected, "Using selected font “{family}”."),
        RawMessage::plain(FontUsingDefault, "Using default font “{family}”."),
        RawMessage::plain(FontUsingPlatform, "Using platform default font."),
        RawMessage::plain(
            FontFallbackBundled,
            "Selected font “{family}” is unavailable. Showing the bundled fallback “{fallback}”. Your choice was kept.",
        ),
        RawMessage::plain(
            FontFallbackPlatform,
            "Selected font “{family}” is unavailable. Showing the platform default. Your choice was kept.",
        ),
        RawMessage::plain(
            FontInvalidPreference,
            "Saved font settings are invalid and were left unchanged. Using defaults for this session.",
        ),
        RawMessage::plain(
            FontFutureSource,
            "Saved font settings use a newer format. Fonts are read-only in this version.",
        ),
        RawMessage::plain(FontSaving, "Saving font preference…"),
        RawMessage::plain(
            FontSaved,
            "Font preference saved. Preview only — not yet applied to app views.",
        ),
        RawMessage::plain(
            FontSavedSession,
            "Saved for this session; preview only — not yet applied to app views.",
        ),
        RawMessage::plain(
            FontSaveUncertain,
            "The save result is uncertain; this font preference applies to this session’s preview only.",
        ),
        RawMessage::plain(HomeNewMd, "New Markdown (.md)"),
        RawMessage::plain(HomeNewMdx, "New Markdown (.mdx)"),
        RawMessage::plain(HomeNewLatex, "New LaTeX document"),
        RawMessage::plain(HomeOpenLatex, "Open LaTeX file (memory only)…"),
        RawMessage::plain(TexTabTitle, "Untitled LaTeX"),
        RawMessage::plain(TexEditorLabel, "LaTeX source"),
        RawMessage::plain(TexSourceBadge, "LaTeX source — memory only"),
        RawMessage::plain(TexUndo, "Undo LaTeX edit"),
        RawMessage::plain(TexRedo, "Redo LaTeX edit"),
        RawMessage::plain(TexOpenPending, "Waiting for a file selection…"),
        RawMessage::plain(TexOpenCancelled, "No file was selected; no tab was added."),
        RawMessage::plain(
            TexOpenNotTex,
            "The selected file is not a .tex file; no tab was opened.",
        ),
        RawMessage::plain(
            TexOpenTooLarge,
            "The selected file exceeds the memory-only open limit; no tab was opened.",
        ),
        RawMessage::plain(
            TexOpenInvalidText,
            "The selected file is not plain UTF-8 text without NUL characters; no tab was opened.",
        ),
        RawMessage::plain(
            TexOpenUnreadable,
            "The selected file could not be read; no tab was opened.",
        ),
        RawMessage::plain(
            TexOpenStateChanged,
            "The file was not opened because the window state changed; no tab was added.",
        ),
        RawMessage::plain(
            TexOpenExhausted,
            "The in-memory open sequence is exhausted; no tab was opened.",
        ),
        RawMessage::plain(HomeOpenDiskFile, "Open Markdown file…"),
        RawMessage::plain(
            NoteStatusClean,
            "No unsaved changes (memory only; not saved)",
        ),
        RawMessage::plain(NoteStatusDirty, "Unsaved changes — memory only, not saved"),
        RawMessage::plain(NoteStatusCleanSaved, "No unsaved changes (saved to file)."),
        RawMessage::plain(NoteStatusDirtySaved, "Unsaved changes — not saved to file."),
        RawMessage::plain(
            NoteStatusComposing,
            "Composition pending (preedit is not document text)",
        ),
        RawMessage::plain(
            NoteStatusReconciling,
            "Save result unconfirmed — saving and closing are blocked.",
        ),
        RawMessage::plain(NoteTabCloseLabel, "Close #{display} {title}"),
        RawMessage::plain(
            NoteCloseTabTitle,
            "Close #{display} {title}? Unsaved changes will be lost when this tab closes.",
        ),
        RawMessage::plain(
            NoteCloseWindowTitle,
            "Close window with unsaved changes in #{display} {title}?",
        ),
        RawMessage::plain(NoteCloseSaveDisabled, "Save (disabled)"),
        RawMessage::plain(NoteCloseSaveCopy, "Save a copy…"),
        RawMessage::plain(NoteCloseDiscard, "Discard"),
        RawMessage::plain(NoteCloseCancel, "Cancel"),
        RawMessage::plain(HomeCheckDataLocations, "Check data locations"),
        RawMessage::plain(
            DataLocationCheckNote,
            "Read-only check of the two proposed data locations and the pending migration intent marker. Nothing is selected, verified, created, or migrated.",
        ),
        RawMessage::plain(DataLocationStatusChecking, "checking"),
        RawMessage::plain(DataLocationStatusAbsent, "absent"),
        RawMessage::plain(DataLocationStatusPresentUnverified, "present-unverified"),
        RawMessage::plain(DataLocationStatusFailed, "failed"),
        RawMessage::plain(DataLocationPreviewLegacy, "Preview legacy data (read-only)"),
        RawMessage::plain(
            DataLocationReviewIntent,
            "Review pending migration intent (read-only)",
        ),
        RawMessage::plain(DataLocationRetry, "Retry"),
        RawMessage::plain(DataLocationCancel, "Cancel"),
        RawMessage::plain(StartupCreateEmptyEntry, "Create empty data folder…"),
        RawMessage::plain(StartupObserveExistingEntry, "Observe existing data folder…"),
        RawMessage::plain(StartupConfirm, "Confirm"),
        RawMessage::plain(StartupRetryCheck, "Retry check"),
        RawMessage::plain(StartupCancelCheck, "Cancel check"),
        RawMessage::plain(StartupCreateTitle, "Create empty data folder"),
        RawMessage::plain(
            StartupCreateNote,
            "Only the checked locations and one bounded target are shown. Nothing is opened or connected.",
        ),
        RawMessage::plain(StartupCreateSingleTarget, "Single target"),
        RawMessage::plain(
            StartupCreateImpact,
            "This creates only the empty folder and its root record. No files are opened, no migration runs, and no settings, documents or services are connected.",
        ),
        RawMessage::plain(
            StartupCreateBoundary,
            "Missing parent folders are not created, and no settings, database, indexes, files, migration or services are opened or connected.",
        ),
        RawMessage::plain(StartupCreateRunningTitle, "Creating empty data folder"),
        RawMessage::plain(
            StartupCreateRunningMessage,
            "Creating the single empty folder and its root record…",
        ),
        RawMessage::plain(
            StartupCreateCancelRequested,
            "Cancellation requested; waiting for the creation operation to stop…",
        ),
        RawMessage::plain(
            StartupCreateResultBoundary,
            "This result is a limited structural report only; it does not connect settings, documents or services.",
        ),
        RawMessage::plain(
            StartupObserveTitle,
            "Observe existing data folder (read-only)",
        ),
        RawMessage::plain(
            StartupObserveRunningMessage,
            "Reading the existing folder record structure without creating or changing anything…",
        ),
        RawMessage::plain(
            StartupObserveBoundary,
            "Observation is a read-only structural report only; it grants no service permission and is not a creation receipt.",
        ),
        RawMessage::plain(StartupKindSuccess, "success"),
        RawMessage::plain(StartupKindNoChange, "no-change"),
        RawMessage::plain(StartupKindAlreadyPresent, "already-present"),
        RawMessage::plain(StartupKindMayHaveChanged, "may-have-changed"),
        RawMessage::plain(StartupKindUncertain, "uncertain"),
        RawMessage::plain(StartupKindFailed, "failed"),
        RawMessage::plain(StartupKindStale, "stale"),
        RawMessage::plain(StartupKindBusy, "busy"),
        RawMessage::plain(StartupKindRejected, "rejected"),
        RawMessage::plain(StartupKindObserved, "observed"),
        RawMessage::plain(VerifiedCreateEntry, "Create and use data folder…"),
        RawMessage::plain(VerifiedVerifyEntry, "Verify and use data folder…"),
        RawMessage::plain(VerifiedConfirmCreateTitle, "Create and use data folder"),
        RawMessage::plain(VerifiedConfirmVerifyTitle, "Verify and use data folder"),
        RawMessage::plain(
            VerifiedConfirmCreateImpact,
            "This creates only the empty data folder and its root record, then authorizes the folder for this session. No files are migrated or opened, and no settings, documents or services are connected.",
        ),
        RawMessage::plain(
            VerifiedConfirmVerifyImpact,
            "This verifies the existing data folder record and authorizes it for this session. Nothing is created, overwritten or deleted, and no settings, documents or services are connected.",
        ),
        RawMessage::plain(VerifiedActionCreateAndUse, "Create and use"),
        RawMessage::plain(VerifiedActionVerifyAndUse, "Verify and use"),
        RawMessage::plain(VerifiedRunningTitle, "Authorizing data folder"),
        RawMessage::plain(
            VerifiedRunningMessage,
            "Authorizing the checked data folder for this session…",
        ),
        RawMessage::plain(
            VerifiedRunningCancelRequested,
            "Cancellation requested; waiting for the authorization operation to stop…",
        ),
        RawMessage::plain(
            VerifiedReadyStatus,
            "Data folder authorized for this session. Settings, documents and services are not connected.",
        ),
        RawMessage::plain(
            VerifiedInvalidStatus,
            "The data folder authorization is no longer current; settings, documents and services are not connected.",
        ),
        RawMessage::plain(VerifiedRecheck, "Check data folder again"),
        RawMessage::plain(StartupKindAuthorized, "authorized"),
        RawMessage::plain(StartupKindRefused, "refused"),
        RawMessage::plain(StartupKindIndeterminate, "indeterminate"),
        RawMessage::plain(StartupKindCancelled, "cancelled"),
        RawMessage::plain(StartupPendingCount, "Pending opens: {count}"),
        RawMessage::plain(
            StartupPendingRejectedCount,
            "Command line rejected: {count} argument(s); nothing was queued.",
        ),
        RawMessage::plain(StartupPendingFirstId, "First request ID: {id}"),
        RawMessage::plain(
            StartupPendingNotOpened,
            "Not opened yet — pending opens wait for a verified data root.",
        ),
        RawMessage::plain(
            StartupPendingRootUnverified,
            "Data root is not verified yet; no file has been read.",
        ),
        RawMessage::plain(
            StartupPendingNotKept,
            "Pending opens are not kept after exit.",
        ),
        RawMessage::plain(StartupPendingCancelFirst, "Cancel first pending open"),
        RawMessage::plural(SelectionCount, &PLURAL),
        RawMessage::plain(TexOutlineToggle, "Outline"),
        RawMessage::plain(TexOutlineEmpty, "No section or include commands found."),
        RawMessage::plain(TexOutlineTruncated, "More structure entries were omitted."),
    ];
    entries.extend(super::startup_surfaces::en::entries());
    entries.extend(super::data_location_check::en::entries());
    entries.extend(super::tex_save::en::entries());
    entries.extend(super::tex_copy::en::entries());
    entries.extend(super::tex_project::en::entries());
    entries.extend(super::note_overlays::en::entries());
    entries.extend(super::note_home::en::entries());
    entries.extend(super::note_actions::en::entries());
    entries.extend(super::note_save::en::entries());
    entries.extend(super::note_save_history::en::entries());
    entries.extend(super::engine_startup::en::entries());
    entries.extend(super::writer::en::entries());
    entries
}
