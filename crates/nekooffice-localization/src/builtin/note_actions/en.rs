use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSaveCopyAction, "Save a copy to a new file…"),
        RawMessage::plain(NoteSaveCopyPending, "Waiting for a new file path…"),
        RawMessage::plain(NoteSaveCopyRunning, "Saving a copy…"),
        RawMessage::plain(
            NoteCopySaved,
            "A copy was saved to the selected new file. This document and its save state were not changed.",
        ),
        RawMessage::plain(
            NoteCopySavedPromptSingle,
            "A copy was saved to the selected new file. This tab still has unsaved changes; choose Discard to close or Cancel to keep it.",
        ),
        RawMessage::plain(
            NoteCopySavedPromptWindow,
            "A copy was saved to the selected new file. This tab still has unsaved changes; choose Discard to continue closing or Cancel to keep it.",
        ),
        RawMessage::plain(
            NoteCopyCancelled,
            "Save copy cancelled; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyDialogUnavailable,
            "The save dialog is unavailable; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyPathInvalid,
            "The selected path cannot be used as a new file; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyExtension,
            "The selected file name must end in .md or .mdx; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyTooLarge,
            "The note is larger than the 8 MiB copy limit; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyTargetExists,
            "The selected file already exists; nothing was overwritten.",
        ),
        RawMessage::plain(
            NoteCopyTargetConflict,
            "The selected path could not be safely used as a new file; nothing was overwritten or written.",
        ),
        RawMessage::plain(
            NoteCopyParentMissing,
            "The selected file's folder no longer exists; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyParentNotDirectory,
            "The selected file's parent is not a directory; no file was written.",
        ),
        RawMessage::plain(
            NoteCopySymlink,
            "The selected path is a symlink or contains a symlink; it was not followed and no file was written.",
        ),
        RawMessage::plain(
            NoteCopyPermission,
            "The selected folder could not be written: permission denied; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyUnsupported,
            "The required safe create-only open is not supported here; no fallback was attempted and no file was written.",
        ),
        RawMessage::plain(
            NoteCopyOsError,
            "The copy could not be written because of an operating-system error; no file was created.",
        ),
        RawMessage::plain(
            NoteCopyCancelledPrePublish,
            "Saving the copy was cancelled before the file was published; no new file was created.",
        ),
        RawMessage::plain(
            NoteCopyNotPublished,
            "The copy could not be written; no new file was created.",
        ),
        RawMessage::plain(
            NoteCopyUnconfirmed,
            "The copy could not be confirmed; the selected file may or may not exist. Check the path before retrying.",
        ),
        RawMessage::plain(
            NoteCopyStateChanged,
            "The copy was not started because the window state changed; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyBusy,
            "Another copy operation is still finishing; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyTicketExhausted,
            "Could not start saving a copy because the in-memory ticket is exhausted; no file was written.",
        ),
        RawMessage::plain(
            NoteCopyWorkerPanic,
            "The copy worker stopped unexpectedly. The selected file may or may not exist; check the path.",
        ),
        RawMessage::plain(NoteUndo, "Undo"),
        RawMessage::plain(NoteRedo, "Redo"),
        RawMessage::plain(
            NoteHistoryRevisionExhausted,
            "Could not change the text because the revision sequence is exhausted; the history was not changed.",
        ),
        RawMessage::plain(NoteRenameAction, "Rename…"),
        RawMessage::plain(NoteRenameInputLabel, "Document title"),
        RawMessage::plain(NoteRenameConfirm, "Save title"),
        RawMessage::plain(NoteRenameEmpty, "Enter a title; the title was not changed."),
        RawMessage::plain(
            NoteRenameTooLong,
            "The title is too long; the title was not changed.",
        ),
        RawMessage::plain(
            NoteRenameTabMissing,
            "The tab is no longer open; the title was not changed.",
        ),
    ]
}
