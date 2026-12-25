//! Pure contracts and result mapping for create-only TeX first save.

use nekooffice_docs::{SaveResult, SaveTargetId};
use nekooffice_localization::MessageId;
use nekooffice_platform::{
    MAX_SELECTED_FILE_BYTES, SelectedFileTarget, SelectedFileTargetError, SelectedFileWriteOutcome,
    SelectedFileWriteRequestError,
};
use nsh_core::file_dialog::{FileFilter, SaveDialog};

use super::note_session_tex_save::CapturedTexSave;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TexSaveContext {
    pub(crate) ticket: u64,
    pub(crate) display: u64,
    pub(crate) captured: CapturedTexSave,
    pub(crate) target: Option<SelectedFileTarget>,
    pub(crate) invalidated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TexSaveFeedback {
    Status(MessageId),
    Error(MessageId),
}

impl TexSaveFeedback {
    pub(crate) const fn message(self) -> MessageId {
        match self {
            Self::Status(id) | Self::Error(id) => id,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TexSaveControlState {
    Available,
    Pending,
    Blocked,
    Reconciling,
    BoundClean,
    NoBaseline,
}

pub(crate) fn tex_save_dialog() -> SaveDialog {
    SaveDialog::new()
        .title("Save")
        .button_label("Save")
        .file_name("Untitled.tex")
        .filter(FileFilter::new("LaTeX", ["tex"]))
}

pub(crate) fn tex_first_save_target_id(ticket: u64) -> SaveTargetId {
    SaveTargetId::new(format!("tex-first-save:{ticket}"))
}

pub(crate) fn tex_save_bytes_within_limit(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_SELECTED_FILE_BYTES
}

pub(crate) fn tex_save_target_error(error: SelectedFileTargetError) -> MessageId {
    match error {
        SelectedFileTargetError::UnsupportedExtension => MessageId::TexSaveNotTex,
        SelectedFileTargetError::Empty
        | SelectedFileTargetError::NulByte
        | SelectedFileTargetError::Relative
        | SelectedFileTargetError::RootPath
        | SelectedFileTargetError::TrailingSeparator
        | SelectedFileTargetError::EmptySegment
        | SelectedFileTargetError::CurrentDirectory
        | SelectedFileTargetError::ParentDirectory
        | SelectedFileTargetError::LeafTooLong
        | SelectedFileTargetError::InvalidLeafEncoding => MessageId::TexSaveNotCreated,
    }
}

pub(crate) fn tex_save_request_error(error: SelectedFileWriteRequestError) -> TexSaveFeedback {
    match error {
        SelectedFileWriteRequestError::BytesTooLong => {
            TexSaveFeedback::Error(MessageId::TexSaveNotCreated)
        }
        SelectedFileWriteRequestError::ZeroAttempt => {
            TexSaveFeedback::Error(MessageId::TexSaveNotStarted)
        }
    }
}

pub(crate) fn tex_save_feedback(
    result: SaveResult,
    outcome: Option<SelectedFileWriteOutcome>,
    _panicked: bool,
) -> TexSaveFeedback {
    match result {
        SaveResult::Clean => TexSaveFeedback::Status(MessageId::TexSaveSaved),
        SaveResult::StillDirty => TexSaveFeedback::Status(MessageId::TexSaveStillDirty),
        SaveResult::Cancelled => TexSaveFeedback::Error(MessageId::TexSaveCancelled),
        SaveResult::Failed => TexSaveFeedback::Error(match outcome {
            Some(SelectedFileWriteOutcome::TargetExists) => MessageId::TexSaveExists,
            _ => MessageId::TexSaveNotCreated,
        }),
        SaveResult::Unknown => TexSaveFeedback::Error(MessageId::TexSaveUnknown),
        SaveResult::Stale => TexSaveFeedback::Error(MessageId::TexSaveStale),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_errors_map_exactly_before_any_ticket() {
        assert_eq!(
            tex_save_target_error(SelectedFileTargetError::UnsupportedExtension),
            MessageId::TexSaveNotTex
        );
        for error in [
            SelectedFileTargetError::Empty,
            SelectedFileTargetError::NulByte,
            SelectedFileTargetError::Relative,
            SelectedFileTargetError::RootPath,
            SelectedFileTargetError::TrailingSeparator,
            SelectedFileTargetError::EmptySegment,
            SelectedFileTargetError::CurrentDirectory,
            SelectedFileTargetError::ParentDirectory,
            SelectedFileTargetError::LeafTooLong,
            SelectedFileTargetError::InvalidLeafEncoding,
        ] {
            assert_eq!(tex_save_target_error(error), MessageId::TexSaveNotCreated);
        }
    }

    #[test]
    fn save_results_and_port_outcomes_map_to_frozen_feedback() {
        assert_eq!(
            tex_save_feedback(SaveResult::Clean, None, false),
            TexSaveFeedback::Status(MessageId::TexSaveSaved)
        );
        assert_eq!(
            tex_save_feedback(SaveResult::StillDirty, None, false),
            TexSaveFeedback::Status(MessageId::TexSaveStillDirty)
        );
        assert_eq!(
            tex_save_feedback(SaveResult::Stale, None, false),
            TexSaveFeedback::Error(MessageId::TexSaveStale)
        );
        assert_eq!(
            tex_save_feedback(
                SaveResult::Failed,
                Some(SelectedFileWriteOutcome::TargetExists),
                false
            ),
            TexSaveFeedback::Error(MessageId::TexSaveExists)
        );
        for outcome in [
            SelectedFileWriteOutcome::TargetConflict,
            SelectedFileWriteOutcome::Failed,
            SelectedFileWriteOutcome::ParentMissing,
            SelectedFileWriteOutcome::ParentNotDirectory,
            SelectedFileWriteOutcome::UnsafePath,
            SelectedFileWriteOutcome::PermissionDenied,
            SelectedFileWriteOutcome::Unsupported,
            SelectedFileWriteOutcome::Unavailable,
        ] {
            assert_eq!(
                tex_save_feedback(SaveResult::Failed, Some(outcome), false),
                TexSaveFeedback::Error(MessageId::TexSaveNotCreated)
            );
        }
        assert_eq!(
            tex_save_feedback(SaveResult::Unknown, None, true),
            TexSaveFeedback::Error(MessageId::TexSaveUnknown)
        );
        assert_eq!(
            tex_save_feedback(SaveResult::Cancelled, None, false),
            TexSaveFeedback::Error(MessageId::TexSaveCancelled)
        );
    }

    #[test]
    fn dialog_and_target_id_are_frozen() {
        let dialog = tex_save_dialog();
        assert_eq!(dialog.title.as_deref(), Some("Save"));
        assert_eq!(dialog.button_label.as_deref(), Some("Save"));
        assert_eq!(dialog.file_name.as_deref(), Some("Untitled.tex"));
        assert_eq!(dialog.filters.len(), 1);
        assert_eq!(dialog.filters[0].name, "LaTeX");
        assert_eq!(dialog.filters[0].extensions, vec!["tex"]);
        assert_eq!(
            tex_first_save_target_id(4),
            SaveTargetId::new("tex-first-save:4")
        );
    }
}
