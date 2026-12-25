//! Immutable active-tab copy capture for the create-only save-copy flow.
//!
//! The kind comes from the docs `TabSnapshot.format` fact source rather than a
//! duplicated field on the note state; the bytes are the complete assembled
//! source snapshot taken at click time.

use nekooffice_docs::{OpenId, PromptToken, WriterFormat};
use nekooffice_localization::MessageId;
use nekooffice_platform::{
    SelectedFileTargetError, SelectedFileWriteOutcome, SelectedFileWriteRequestError,
};
use nsh_core::file_dialog::{FileFilter, SaveDialog};

use super::note_session::NoteSession;
use super::{NoteError, NoteKind};

/// Immutable bytes and identity captured when a save-copy starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedCopy {
    pub open: OpenId,
    pub kind: NoteKind,
    pub bytes: Vec<u8>,
}

/// Which UI owns the in-flight copy and its feedback channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyContext {
    Active(OpenId),
    ClosePrompt { token: PromptToken, open: OpenId },
}

impl NoteSession {
    /// Capture the active Markdown tab's kind and assembled source bytes.
    pub fn capture_active_copy(&self) -> Result<CapturedCopy, NoteError> {
        let open = self
            .workspace
            .active_document()
            .ok_or(NoteError::NoActiveDocument)?;
        self.capture_copy(open)
    }

    /// Capture one Markdown tab by identity; the tab need not be active.
    pub fn capture_copy(&self, open: OpenId) -> Result<CapturedCopy, NoteError> {
        let snapshot = self
            .workspace
            .snapshot(open)
            .ok_or(NoteError::NoActiveDocument)?;
        let kind = match snapshot.format.writer() {
            Some(WriterFormat::Md) => NoteKind::Md,
            Some(WriterFormat::Mdx) => NoteKind::Mdx,
            _ => return Err(NoteError::NoActiveDocument),
        };
        let tab = self.tabs.get(&open).ok_or(NoteError::NoActiveDocument)?;
        Ok(CapturedCopy {
            open,
            kind,
            bytes: tab.source.assembled().into_bytes(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyFeedback {
    Status(MessageId),
    Error(MessageId),
}

pub(crate) fn prompt_success_text(window: bool) -> MessageId {
    if window {
        MessageId::NoteCopySavedPromptWindow
    } else {
        MessageId::NoteCopySavedPromptSingle
    }
}

pub(crate) fn copy_feedback_for(
    context: CopyContext,
    prompt_window: bool,
    outcome: SelectedFileWriteOutcome,
) -> CopyFeedback {
    match (context, outcome) {
        (CopyContext::ClosePrompt { .. }, SelectedFileWriteOutcome::Created) => {
            CopyFeedback::Status(prompt_success_text(prompt_window))
        }
        _ => outcome_feedback(outcome),
    }
}

pub(crate) fn outcome_feedback(outcome: SelectedFileWriteOutcome) -> CopyFeedback {
    match outcome {
        SelectedFileWriteOutcome::Created => CopyFeedback::Status(MessageId::NoteCopySaved),
        SelectedFileWriteOutcome::Cancelled => {
            CopyFeedback::Error(MessageId::NoteCopyCancelledPrePublish)
        }
        SelectedFileWriteOutcome::TargetExists => {
            CopyFeedback::Error(MessageId::NoteCopyTargetExists)
        }
        SelectedFileWriteOutcome::TargetConflict => {
            CopyFeedback::Error(MessageId::NoteCopyTargetConflict)
        }
        SelectedFileWriteOutcome::Failed => CopyFeedback::Error(MessageId::NoteCopyNotPublished),
        SelectedFileWriteOutcome::Unconfirmed => {
            CopyFeedback::Error(MessageId::NoteCopyUnconfirmed)
        }
        SelectedFileWriteOutcome::ParentMissing => {
            CopyFeedback::Error(MessageId::NoteCopyParentMissing)
        }
        SelectedFileWriteOutcome::ParentNotDirectory => {
            CopyFeedback::Error(MessageId::NoteCopyParentNotDirectory)
        }
        SelectedFileWriteOutcome::UnsafePath => CopyFeedback::Error(MessageId::NoteCopySymlink),
        SelectedFileWriteOutcome::PermissionDenied => {
            CopyFeedback::Error(MessageId::NoteCopyPermission)
        }
        SelectedFileWriteOutcome::Unsupported => {
            CopyFeedback::Error(MessageId::NoteCopyUnsupported)
        }
        SelectedFileWriteOutcome::Unavailable => CopyFeedback::Error(MessageId::NoteCopyOsError),
    }
}

pub(crate) fn target_error_message(error: SelectedFileTargetError) -> MessageId {
    match error {
        SelectedFileTargetError::UnsupportedExtension => MessageId::NoteCopyExtension,
        _ => MessageId::NoteCopyPathInvalid,
    }
}

pub(crate) fn request_error_message(error: SelectedFileWriteRequestError) -> MessageId {
    match error {
        SelectedFileWriteRequestError::BytesTooLong => MessageId::NoteCopyTooLarge,
        SelectedFileWriteRequestError::ZeroAttempt => MessageId::NoteCopyStateChanged,
    }
}

pub(crate) fn copy_state_changed(
    prompt_live: bool,
    panel_open: bool,
    same_target: bool,
    input_pending: bool,
) -> bool {
    prompt_live || panel_open || !same_target || input_pending
}

pub(crate) fn save_dialog(kind: NoteKind) -> SaveDialog {
    let file_name = match kind {
        NoteKind::Md => "Untitled.md",
        NoteKind::Mdx => "Untitled.mdx",
    };
    SaveDialog::new()
        .title("Save a copy")
        .button_label("Save a copy")
        .file_name(file_name)
        .filter(FileFilter::new("Markdown", ["md", "mdx"]))
}
#[cfg(test)]
mod tests {
    use super::*;
    use nekooffice_platform::MAX_SELECTED_FILE_BYTES;
    #[test]
    fn every_outcome_maps_to_the_frozen_message() {
        for (outcome, expected, is_status) in [
            (
                SelectedFileWriteOutcome::Created,
                MessageId::NoteCopySaved,
                true,
            ),
            (
                SelectedFileWriteOutcome::Cancelled,
                MessageId::NoteCopyCancelledPrePublish,
                false,
            ),
            (
                SelectedFileWriteOutcome::TargetExists,
                MessageId::NoteCopyTargetExists,
                false,
            ),
            (
                SelectedFileWriteOutcome::TargetConflict,
                MessageId::NoteCopyTargetConflict,
                false,
            ),
            (
                SelectedFileWriteOutcome::Failed,
                MessageId::NoteCopyNotPublished,
                false,
            ),
            (
                SelectedFileWriteOutcome::Unconfirmed,
                MessageId::NoteCopyUnconfirmed,
                false,
            ),
            (
                SelectedFileWriteOutcome::ParentMissing,
                MessageId::NoteCopyParentMissing,
                false,
            ),
            (
                SelectedFileWriteOutcome::ParentNotDirectory,
                MessageId::NoteCopyParentNotDirectory,
                false,
            ),
            (
                SelectedFileWriteOutcome::UnsafePath,
                MessageId::NoteCopySymlink,
                false,
            ),
            (
                SelectedFileWriteOutcome::PermissionDenied,
                MessageId::NoteCopyPermission,
                false,
            ),
            (
                SelectedFileWriteOutcome::Unsupported,
                MessageId::NoteCopyUnsupported,
                false,
            ),
            (
                SelectedFileWriteOutcome::Unavailable,
                MessageId::NoteCopyOsError,
                false,
            ),
        ] {
            match outcome_feedback(outcome) {
                CopyFeedback::Status(message) if is_status => assert_eq!(message, expected),
                CopyFeedback::Error(message) if !is_status => assert_eq!(message, expected),
                other => panic!("unexpected feedback for {outcome:?}: {other:?}"),
            }
        }
    }
    #[test]
    fn target_request_and_state_helpers_map_fail_closed() {
        assert_eq!(
            target_error_message(SelectedFileTargetError::UnsupportedExtension),
            MessageId::NoteCopyExtension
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
            assert_eq!(target_error_message(error), MessageId::NoteCopyPathInvalid);
        }
        assert_eq!(
            request_error_message(SelectedFileWriteRequestError::BytesTooLong),
            MessageId::NoteCopyTooLarge
        );
        assert_eq!(
            request_error_message(SelectedFileWriteRequestError::ZeroAttempt),
            MessageId::NoteCopyStateChanged
        );
        assert!(!copy_state_changed(false, false, true, false));
        assert!(copy_state_changed(true, false, true, false));
        assert!(copy_state_changed(false, true, true, false));
        assert!(copy_state_changed(false, false, false, false));
        assert!(copy_state_changed(false, false, true, true));
    }

    #[test]
    fn state_changed_copy_is_prepublish_only_while_worker_outcomes_map_truthfully() {
        // The pre-worker dialog guard still rejects a pending composition.
        assert!(copy_state_changed(false, false, true, true));
        // The worker guard has already attempted the write, so even a Created
        // outcome maps to success and never the pre-publish "not started" copy.
        assert_eq!(
            outcome_feedback(SelectedFileWriteOutcome::Created),
            CopyFeedback::Status(MessageId::NoteCopySaved)
        );
        assert_ne!(MessageId::NoteCopySaved, MessageId::NoteCopyStateChanged);
    }

    #[test]
    fn capture_copy_reads_background_tabs_and_rejects_missing_or_non_writer() {
        use crate::note::{NoteError, NoteKind, NoteSeed};
        use nekooffice_docs::{CloseProgress, DocumentFormat, DocumentId, OpenResult, Page};
        let mut session = NoteSession::new(NoteSeed::default());
        let first = session.new_note(NoteKind::Md).expect("md");
        let generation = session.mount_editor(first).expect("mount");
        session
            .edit_from_editor(first, generation, None, "background")
            .expect("edit");
        let second = session.new_note(NoteKind::Mdx).expect("mdx");
        assert_eq!(
            session.active(),
            nekooffice_docs::ActiveView::Document(second)
        );
        let captured = session.capture_copy(first).expect("background tab copy");
        assert_eq!(captured.open, first);
        assert_eq!(captured.kind, NoteKind::Md);
        assert_eq!(captured.bytes, b"background");
        let third = session.new_note(NoteKind::Md).expect("third");
        match session.begin_close_tab(third).expect("close clean third") {
            CloseProgress::Done(_) => {}
            other => panic!("unexpected close progress: {other:?}"),
        }
        assert_eq!(
            session.capture_copy(third),
            Err(NoteError::NoActiveDocument)
        );
        let open = match session.workspace.new_document(
            DocumentId::new("sheet-1"),
            "Sheet",
            DocumentFormat::Sheet,
        ) {
            OpenResult::Opened(open) => open,
            other => panic!("unexpected open result: {other:?}"),
        };
        assert_eq!(session.capture_copy(open), Err(NoteError::NoActiveDocument));
        session.show_page(Page::Home).expect("home");
        assert_eq!(
            session.capture_active_copy(),
            Err(NoteError::NoActiveDocument)
        );
    }

    #[test]
    fn prompt_success_copy_is_context_and_window_specific() {
        use crate::note::{NoteKind, NoteSeed};
        use nekooffice_docs::CloseProgress;
        assert_eq!(
            prompt_success_text(false),
            MessageId::NoteCopySavedPromptSingle
        );
        assert_eq!(
            prompt_success_text(true),
            MessageId::NoteCopySavedPromptWindow
        );
        assert_ne!(prompt_success_text(false), prompt_success_text(true));
        assert_ne!(prompt_success_text(false), MessageId::NoteCopySaved);
        assert_ne!(prompt_success_text(true), MessageId::NoteCopySaved);
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_note(NoteKind::Md).expect("md");
        let generation = session.mount_editor(open).expect("mount");
        session
            .edit_from_editor(open, generation, None, "dirty")
            .expect("edit");
        let token = match session.begin_close_tab(open).expect("close") {
            CloseProgress::Prompt(prompt) => prompt.token,
            other => panic!("unexpected close progress: {other:?}"),
        };
        let prompt = CopyContext::ClosePrompt { token, open };
        let active = CopyContext::Active(open);
        assert_eq!(
            copy_feedback_for(active, false, SelectedFileWriteOutcome::Created),
            CopyFeedback::Status(MessageId::NoteCopySaved)
        );
        assert_eq!(
            copy_feedback_for(prompt, false, SelectedFileWriteOutcome::Created),
            CopyFeedback::Status(MessageId::NoteCopySavedPromptSingle)
        );
        assert_eq!(
            copy_feedback_for(prompt, true, SelectedFileWriteOutcome::Created),
            CopyFeedback::Status(MessageId::NoteCopySavedPromptWindow)
        );
        for outcome in [
            SelectedFileWriteOutcome::TargetExists,
            SelectedFileWriteOutcome::Unconfirmed,
            SelectedFileWriteOutcome::Failed,
        ] {
            assert_eq!(
                copy_feedback_for(prompt, false, outcome),
                outcome_feedback(outcome)
            );
        }
    }

    #[test]
    fn save_dialog_matches_the_frozen_request_shape() {
        for (kind, name) in [
            (NoteKind::Md, "Untitled.md"),
            (NoteKind::Mdx, "Untitled.mdx"),
        ] {
            let dialog = save_dialog(kind);
            assert_eq!(dialog.title.as_deref(), Some("Save a copy"));
            assert_eq!(dialog.button_label.as_deref(), Some("Save a copy"));
            assert_eq!(dialog.file_name.as_deref(), Some(name));
            assert_eq!(dialog.filters.len(), 1);
            assert_eq!(dialog.filters[0].name, "Markdown");
            assert_eq!(dialog.filters[0].extensions, vec!["md", "mdx"]);
        }
        assert_eq!(MAX_SELECTED_FILE_BYTES, 8_388_608);
    }
}
