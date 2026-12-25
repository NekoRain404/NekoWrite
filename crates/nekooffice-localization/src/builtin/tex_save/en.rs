use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexSave, "Save…"),
        RawMessage::plain(TexSavePending, "Waiting for a save location…"),
        RawMessage::plain(TexSaveRunning, "Saving…"),
        RawMessage::plain(TexSaveSaved, "Saved to the selected file."),
        RawMessage::plain(
            TexSaveStillDirty,
            "Saved the captured version; newer edits are still unsaved.",
        ),
        RawMessage::plain(TexSaveCancelled, "Save cancelled; no file was written."),
        RawMessage::plain(
            TexSaveExists,
            "The selected file already exists; nothing was overwritten.",
        ),
        RawMessage::plain(
            TexSaveNotCreated,
            "The file could not be saved; no file was written.",
        ),
        RawMessage::plain(
            TexSaveNotTex,
            "The selected file name must end in .tex; no file was written.",
        ),
        RawMessage::plain(
            TexSaveUnknown,
            "The save could not be confirmed; the selected file may or may not have been created. Saving and closing are blocked because the result is unknown.",
        ),
        RawMessage::plain(
            TexSaveBound,
            "This file has already been created; further saves are not available in this slice.",
        ),
        RawMessage::plain(
            TexSaveBlocked,
            "Save is unavailable while another operation is in progress.",
        ),
        RawMessage::plain(
            TexSaveNotStarted,
            "The save could not be started; no file was written.",
        ),
        RawMessage::plain(
            TexSaveStale,
            "The save result could not be applied because the tab changed; the file may or may not have been created. Check it before retrying.",
        ),
    ]
}
