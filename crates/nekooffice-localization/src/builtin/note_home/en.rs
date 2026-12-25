use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(
            NoteHomeMarkdownNotice,
            "Markdown source: create a tab, open a memory copy, or open a Markdown file from disk. Saving an opened disk file updates that file after a safety check; use Save a copy to create a new file.",
        ),
        RawMessage::plain(
            NoteTemplatesNotice,
            "Templates are not connected in this slice (no vault or catalog). Markdown tabs stay open while you visit Templates; create or open one from Home.",
        ),
        RawMessage::plain(NoteOpenMemoryLabel, "Open Markdown file (memory only)…"),
        RawMessage::plain(NoteOpenPending, "Waiting for a file selection…"),
        RawMessage::plain(NoteOpenCancelled, "No file was selected; no tab was added."),
        RawMessage::plain(NoteOpenReading, "Reading the selected file…"),
        RawMessage::plain(
            NoteNewFailed,
            "Could not open a new memory tab: the in-memory document sequence is exhausted.",
        ),
        RawMessage::plain(
            NoteOpenedCopyNotice,
            "Opened as a memory copy only; the original file is not modified. Saving writes a new file and never overwrites the original.",
        ),
        RawMessage::plain(
            NoteOpenedDiskNotice,
            "Opened from the original file. Saving writes back to this file after a safety check; use Save a copy to create a new file.",
        ),
        RawMessage::plain(NoteEditorLabel, "Markdown source"),
        RawMessage::plain(NoteEditorPlaceholder, "Type Markdown source…"),
        RawMessage::plain(NoteMemorySourceTitle, "Memory source (not saved)"),
        RawMessage::plain(NoteDocumentSourceTitle, "Document source"),
        RawMessage::plain(
            NoteEditRejected,
            "Edit rejected; the source was restored to the last accepted memory text.",
        ),
        RawMessage::plain(NoteRevision, "Revision {revision}"),
        RawMessage::plain(NoteUntitledMd, "Untitled MD"),
        RawMessage::plain(NoteUntitledMdx, "Untitled MDX"),
        RawMessage::plain(
            NoteInputPending,
            "Finish (Enter) or cancel (Esc) the input method composition first.",
        ),
        RawMessage::plain(
            NoteOpenTooLargeMemory,
            "The selected file is larger than the 8 MiB memory-only limit; no tab was opened.",
        ),
        RawMessage::plain(
            NoteOpenNotMarkdown,
            "The selected file is not a .md or .mdx file; no tab was opened.",
        ),
        RawMessage::plain(
            NoteOpenInvalidText,
            "The selected file is not valid UTF-8 text; no tab was opened.",
        ),
        RawMessage::plain(
            NoteOpenUnreadable,
            "The selected file could not be read; no tab was opened.",
        ),
        RawMessage::plain(
            NoteOpenStateChanged,
            "The file was not opened because the window state changed; no tab was added.",
        ),
        RawMessage::plain(
            NoteOpenTicketExhausted,
            "Could not start the file selection because the in-memory ticket is exhausted; no tab was opened.",
        ),
        RawMessage::plain(
            NoteOpenSequenceExhausted,
            "Could not open a new memory tab: the in-memory document sequence is exhausted.",
        ),
        RawMessage::plain(
            NoteDiskDialogUnavailable,
            "The file dialog is unavailable; no tab was added.",
        ),
        RawMessage::plain(
            NoteDiskPathInvalid,
            "The selected path cannot be used as a Markdown file; no tab was opened.",
        ),
        RawMessage::plain(
            NoteDiskTooLarge,
            "The selected file is larger than the 8 MiB open limit; no tab was opened.",
        ),
        RawMessage::plain(
            NoteDiskMissing,
            "The selected file no longer exists; no tab was opened.",
        ),
        RawMessage::plain(
            NoteDiskUnsafe,
            "The selected path is not a safe regular file; it was not opened and no tab was added.",
        ),
        RawMessage::plain(
            NoteDiskUnsafePath,
            "The selected path contains a symlink; it was not followed and no tab was opened.",
        ),
        RawMessage::plain(
            NoteDiskParentMissing,
            "The selected file's folder no longer exists; no tab was opened.",
        ),
        RawMessage::plain(
            NoteDiskParentNotDirectory,
            "The selected file's parent is not a directory; no tab was opened.",
        ),
        RawMessage::plain(
            NoteDiskPermission,
            "The selected file could not be read: permission denied; no tab was opened.",
        ),
        RawMessage::plain(
            NoteDiskUnsupported,
            "This system cannot safely open the selected file; no fallback was attempted and no tab was opened.",
        ),
        RawMessage::plain(
            NoteDiskChanged,
            "The selected file changed while it was being read; no tab was opened. Reopen it to try again.",
        ),
        RawMessage::plain(
            NoteDiskSequenceExhausted,
            "Could not open a new file tab: the in-memory document sequence is exhausted.",
        ),
        RawMessage::plain(
            NoteDiskBusy,
            "Another file operation is still finishing; no tab was opened.",
        ),
        RawMessage::plain(
            NoteDiskFormatConflict,
            "The selected file is already open as a different Markdown format; no tab was added.",
        ),
        RawMessage::plain(
            NoteDiskWorkerPanic,
            "The file open worker stopped unexpectedly; no tab was added.",
        ),
    ]
}
