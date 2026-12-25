use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexCopyAction, "Save a copy…"),
        RawMessage::plain(TexCopyPending, "Waiting for a new file path…"),
        RawMessage::plain(TexCopyRunning, "Saving a copy…"),
        RawMessage::plain(
            TexCopySaved,
            "A copy of the source at the time this action started was saved to the selected new file. This tab and its save state were not changed.",
        ),
        RawMessage::plain(
            TexCopyCancelled,
            "Save copy cancelled; no file was written.",
        ),
        RawMessage::plain(
            TexCopyNotCreated,
            "The copy could not be written; no new file was created.",
        ),
        RawMessage::plain(
            TexCopyUnknown,
            "The copy could not be confirmed; the selected file may or may not exist. Check the path before retrying. This tab was not changed.",
        ),
        RawMessage::plain(
            TexCopyNotStarted,
            "The copy could not be started; no file was written.",
        ),
    ]
}
