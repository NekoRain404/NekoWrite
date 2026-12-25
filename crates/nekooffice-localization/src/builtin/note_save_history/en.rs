use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        NoteSaveHistoryAction => "Save history…",
        NoteSaveHistoryTitle => "Save history",
        NoteSaveHistoryDescription => "Versions saved before this file was overwritten. Restoring creates a new copy; it does not change the current file or this tab.",
        NoteSaveHistoryEmpty => "No saved versions for this file yet.",
        NoteSaveHistoryLoading => "Loading save history…",
        NoteSaveHistoryUnavailable => "Save history is unavailable for the current data folder. No file was changed.",
        NoteSaveHistoryLoadFailed => "Save history could not be loaded. Try again.",
        NoteSaveHistoryEarlierPath => "Earlier path history — confirm before restoring",
        NoteSaveHistoryConfirm => "These versions may belong to another file at this path. Restore as copy anyway…",
        NoteSaveHistoryUnreconciled => "Unreconciled — kept for safety",
        NoteSaveHistoryProtected => "Protected",
        NoteSaveHistoryRestore => "Restore as copy…",
        NoteSaveHistoryRestoreConfirm => "Restore as copy anyway…",
        NoteSaveHistoryRestoring => "Restoring history version…",
        NoteSaveHistoryRetry => "Retry",
        NoteSaveHistoryTicketExhausted => "Could not start history operation because the in-memory ticket is exhausted.",
        NoteSaveHistoryVersionRow => "Version {sequence} · {bytes} bytes · {captured_at_ms} ms",
        NoteSaveHistoryCurrentDocument => "Current document",
        NoteSaveHistoryRestoreTargetExists => "A file already exists at that location. Choose a new name; nothing was overwritten.",
        NoteSaveHistoryRestoreExpired => "This history version is no longer available; reopen Save history.",
        NoteSaveHistoryRestoreIntegrity => "This history version failed its integrity check and was not restored.",
        NoteSaveHistoryRestoreCancelled => "Restore cancelled; no copy was created.",
        NoteSaveHistoryRestoreStale => "The selected history version or document changed; no copy was created.",
        NoteSaveHistoryRestoreCreateFailed => "The copy could not be created. The current file and tab were not changed.",
        NoteSaveHistoryRestoreTooLarge => "This history version is larger than the current 8 MB copy limit and was not restored.",
        NoteSaveHistoryRestoreDialogFailed => "The restore dialog is unavailable; no copy was created.",
        NoteSaveHistoryRestoreExtension => "The selected file name must end in .md or .mdx; no copy was created.",
        NoteSaveHistoryRestorePathInvalid => "The selected path cannot be used as a new file; no copy was created.",
        NoteSaveHistoryRestoreReadbackMismatch => "The copy was created at the selected location, but its contents did not match the selected history version; it was not opened. The copy was kept.",
        NoteSaveHistoryRestoreReadbackUnverified => "The copy was created at the selected location, but it could not be verified; it was not opened. The copy was kept.",
        NoteSaveHistoryRestoreOpenFailed => "The copy was created at the selected location, but it could not be opened in a new tab. The copy was kept. The current file and tab were not changed.",
        NoteSaveHistoryRestoreBusy => "Another file operation is still finishing; no copy was created.",
    }
}
