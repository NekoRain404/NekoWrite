use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenWriter, "Open DOCX/ODT…"),
        RawMessage::plain(WriterOpenPending, "Waiting for a DOCX or ODT file…"),
        RawMessage::plain(WriterOpenReading, "Reading DOCX/ODT preview…"),
        RawMessage::plain(WriterOpenCancelled, "Open cancelled; no tab was created."),
        RawMessage::plain(
            WriterOpenUnsupported,
            "Only .docx and .odt files can be opened in this preview.",
        ),
        RawMessage::plain(
            WriterOpenTooLarge,
            "The selected document exceeds the preview size or archive limits; no tab was created.",
        ),
        RawMessage::plain(
            WriterOpenInvalid,
            "The selected file is not a valid DOCX or ODT document; no tab was created.",
        ),
        RawMessage::plain(
            WriterOpenPasswordProtected,
            "Password-protected documents are not supported in this preview; no tab was created.",
        ),
        RawMessage::plain(
            WriterOpenStateChanged,
            "The document could not be opened because the window changed; no tab was created.",
        ),
        RawMessage::plain(
            WriterOpenExhausted,
            "The document could not be opened because the open request sequence is exhausted; no tab was created.",
        ),
        RawMessage::plain(
            WriterOpenFailed,
            "The document preview could not be prepared; no tab was created.",
        ),
        RawMessage::plain(
            WriterOpenLimitReached,
            "The Writer preview limit has been reached; close a preview tab first.",
        ),
        RawMessage::plain(WriterPreviewBadge, "Read-only text preview"),
        RawMessage::plain(
            WriterPreviewNotice,
            "Read-only plain-text preview. Formatting, tables, images, headers, footers, formulas, uncached fields, tracked deletions, and hidden text are not shown.",
        ),
        RawMessage::plain(
            WriterPreviewTruncated,
            "Preview truncated to the first 262,144 characters; Save a copy still writes the complete original file.",
        ),
        RawMessage::plain(WriterCopy, "Save a copy…"),
        RawMessage::plain(WriterCopyPending, "Waiting for a save location…"),
        RawMessage::plain(WriterCopyRunning, "Saving a copy…"),
        RawMessage::plain(
            WriterCopySaved,
            "Copied the original file to the selected path.",
        ),
        RawMessage::plain(
            WriterCopyCancelled,
            "Save a copy cancelled; no file was written.",
        ),
        RawMessage::plain(
            WriterCopyExists,
            "The selected file already exists; nothing was overwritten.",
        ),
        RawMessage::plain(
            WriterCopyNotCreated,
            "The copy could not be created; no file was written.",
        ),
        RawMessage::plain(
            WriterCopyWrongType,
            "The selected file name must keep the original .docx or .odt extension; no file was written.",
        ),
        RawMessage::plain(
            WriterCopyUnknown,
            "The copy result could not be confirmed; the selected file may or may not exist. Check it before retrying.",
        ),
        RawMessage::plain(
            WriterCopyNotStarted,
            "The copy could not be started; no file was written.",
        ),
        RawMessage::plain(
            WriterCopyStale,
            "The copy result could not be applied because the tab changed; the file may or may not have been created. Check it before retrying.",
        ),
        RawMessage::plain(
            WriterCopyBlocked,
            "Save a copy is unavailable while another operation is in progress.",
        ),
    ]
}
