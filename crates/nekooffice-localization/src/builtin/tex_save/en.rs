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
        RawMessage::plain(TexSaveBound, "No unsaved changes."),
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
        RawMessage::plain(TexSaveBoundAction, "Save"),
        RawMessage::plain(TexSaveReplaced, "Saved to the file."),
        RawMessage::plain(
            TexSaveReplaceCancelled,
            "Save cancelled; nothing was overwritten.",
        ),
        RawMessage::plain(
            TexSaveReplaceUnknown,
            "The save could not be confirmed; the file may or may not have been replaced. Saving and closing are blocked because the result is unknown.",
        ),
        RawMessage::plain(
            TexSaveReplaceNotStarted,
            "The save could not be started; nothing was overwritten.",
        ),
        RawMessage::plain(
            TexSaveReplaceStale,
            "The save result could not be applied because the tab changed; the file may or may not have been replaced. Check it before retrying.",
        ),
        RawMessage::plain(
            TexSaveReplacedStale,
            "The file was replaced, but the tab changed before the save could be applied; this tab was not marked saved.",
        ),
        RawMessage::plain(
            TexSaveNoBaseline,
            "This file cannot be saved because its verified baseline is unavailable; nothing was overwritten.",
        ),
        RawMessage::plain(
            TexSaveChanged,
            "The file changed on disk since it was last saved; nothing was overwritten. Your edits are still unsaved.",
        ),
        RawMessage::plain(
            TexSaveMissing,
            "The saved file or its folder no longer exists; nothing was overwritten. Your edits are still unsaved.",
        ),
        RawMessage::plain(
            TexSaveUnsafe,
            "The saved file or its folder is not safe for replacement; nothing was overwritten. Your edits are still unsaved.",
        ),
        RawMessage::plain(
            TexSavePermission,
            "The file could not be overwritten: permission denied; nothing was overwritten. Your edits are still unsaved.",
        ),
        RawMessage::plain(
            TexSaveReplaceFailed,
            "The file could not be overwritten because of an operating-system error; nothing was overwritten. Your edits are still unsaved.",
        ),
        RawMessage::plain(
            TexSaveTooLarge,
            "The document is larger than the 8 MiB save limit; nothing was overwritten.",
        ),
    ]
}
