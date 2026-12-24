//! Immutable active-tab copy capture for the create-only save-copy flow.
//!
//! The kind comes from the docs `TabSnapshot.format` fact source rather than a
//! duplicated field on the note state; the bytes are the complete assembled
//! source snapshot taken at click time.

use nekooffice_docs::{OpenId, PromptToken, WriterFormat};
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

pub(crate) const SUCCESS_TEXT: &str =
    "A copy was saved to the selected new file. This document and its save state were not changed.";
pub(crate) const PROMPT_SINGLE_SUCCESS_TEXT: &str = "A copy was saved to the selected new file. This tab still has unsaved changes; choose Discard to close or Cancel to keep it.";
pub(crate) const PROMPT_WINDOW_SUCCESS_TEXT: &str = "A copy was saved to the selected new file. This tab still has unsaved changes; choose Discard to continue closing or Cancel to keep it.";
pub(crate) const DIALOG_CANCELLED_TEXT: &str = "Save copy cancelled; no file was written.";
pub(crate) const DIALOG_FAILED_TEXT: &str = "The save dialog is unavailable; no file was written.";
pub(crate) const PATH_INVALID_TEXT: &str =
    "The selected path cannot be used as a new file; no file was written.";
pub(crate) const EXTENSION_TEXT: &str =
    "The selected file name must end in .md or .mdx; no file was written.";
pub(crate) const TOO_LARGE_TEXT: &str =
    "The note is larger than the 8 MiB copy limit; no file was written.";
pub(crate) const TARGET_EXISTS_TEXT: &str =
    "The selected file already exists; nothing was overwritten.";
pub(crate) const TARGET_CONFLICT_TEXT: &str =
    "The selected path could not be safely used as a new file; nothing was overwritten or written.";
pub(crate) const PARENT_MISSING_TEXT: &str =
    "The selected file's folder no longer exists; no file was written.";
pub(crate) const PARENT_NOT_DIRECTORY_TEXT: &str =
    "The selected file's parent is not a directory; no file was written.";
pub(crate) const SYMLINK_TEXT: &str = "The selected path is a symlink or contains a symlink; it was not followed and no file was written.";
pub(crate) const PERMISSION_TEXT: &str =
    "The selected folder could not be written: permission denied; no file was written.";
pub(crate) const UNSUPPORTED_TEXT: &str = "The required safe create-only open is not supported here; no fallback was attempted and no file was written.";
pub(crate) const OS_ERROR_TEXT: &str =
    "The copy could not be written because of an operating-system error; no file was created.";
pub(crate) const CANCELLED_PREPUBLISH_TEXT: &str =
    "Saving the copy was cancelled before the file was published; no new file was created.";
pub(crate) const NOT_PUBLISHED_TEXT: &str =
    "The copy could not be written; no new file was created.";
pub(crate) const UNCONFIRMED_TEXT: &str = "The copy could not be confirmed; the selected file may or may not exist. Check the path before retrying.";
pub(crate) const STATE_CHANGED_TEXT: &str =
    "The copy was not started because the window state changed; no file was written.";
pub(crate) const BUSY_TEXT: &str =
    "Another copy operation is still finishing; no file was written.";
pub(crate) const TICKET_EXHAUSTED_TEXT: &str =
    "Could not start saving a copy because the in-memory ticket is exhausted; no file was written.";
pub(crate) const WORKER_PANIC_TEXT: &str =
    "The copy worker stopped unexpectedly. The selected file may or may not exist; check the path.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyFeedback {
    Status(&'static str),
    Error(&'static str),
}

pub(crate) fn prompt_success_text(window: bool) -> &'static str {
    if window {
        PROMPT_WINDOW_SUCCESS_TEXT
    } else {
        PROMPT_SINGLE_SUCCESS_TEXT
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
        SelectedFileWriteOutcome::Created => CopyFeedback::Status(SUCCESS_TEXT),
        SelectedFileWriteOutcome::Cancelled => CopyFeedback::Error(CANCELLED_PREPUBLISH_TEXT),
        SelectedFileWriteOutcome::TargetExists => CopyFeedback::Error(TARGET_EXISTS_TEXT),
        SelectedFileWriteOutcome::TargetConflict => CopyFeedback::Error(TARGET_CONFLICT_TEXT),
        SelectedFileWriteOutcome::Failed => CopyFeedback::Error(NOT_PUBLISHED_TEXT),
        SelectedFileWriteOutcome::Unconfirmed => CopyFeedback::Error(UNCONFIRMED_TEXT),
        SelectedFileWriteOutcome::ParentMissing => CopyFeedback::Error(PARENT_MISSING_TEXT),
        SelectedFileWriteOutcome::ParentNotDirectory => {
            CopyFeedback::Error(PARENT_NOT_DIRECTORY_TEXT)
        }
        SelectedFileWriteOutcome::UnsafePath => CopyFeedback::Error(SYMLINK_TEXT),
        SelectedFileWriteOutcome::PermissionDenied => CopyFeedback::Error(PERMISSION_TEXT),
        SelectedFileWriteOutcome::Unsupported => CopyFeedback::Error(UNSUPPORTED_TEXT),
        SelectedFileWriteOutcome::Unavailable => CopyFeedback::Error(OS_ERROR_TEXT),
    }
}

pub(crate) fn target_error_message(error: SelectedFileTargetError) -> &'static str {
    match error {
        SelectedFileTargetError::UnsupportedExtension => EXTENSION_TEXT,
        _ => PATH_INVALID_TEXT,
    }
}

pub(crate) fn request_error_message(error: SelectedFileWriteRequestError) -> &'static str {
    match error {
        SelectedFileWriteRequestError::BytesTooLong => TOO_LARGE_TEXT,
        SelectedFileWriteRequestError::ZeroAttempt => STATE_CHANGED_TEXT,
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
            (SelectedFileWriteOutcome::Created, SUCCESS_TEXT, true),
            (
                SelectedFileWriteOutcome::Cancelled,
                CANCELLED_PREPUBLISH_TEXT,
                false,
            ),
            (
                SelectedFileWriteOutcome::TargetExists,
                TARGET_EXISTS_TEXT,
                false,
            ),
            (
                SelectedFileWriteOutcome::TargetConflict,
                TARGET_CONFLICT_TEXT,
                false,
            ),
            (SelectedFileWriteOutcome::Failed, NOT_PUBLISHED_TEXT, false),
            (
                SelectedFileWriteOutcome::Unconfirmed,
                UNCONFIRMED_TEXT,
                false,
            ),
            (
                SelectedFileWriteOutcome::ParentMissing,
                PARENT_MISSING_TEXT,
                false,
            ),
            (
                SelectedFileWriteOutcome::ParentNotDirectory,
                PARENT_NOT_DIRECTORY_TEXT,
                false,
            ),
            (SelectedFileWriteOutcome::UnsafePath, SYMLINK_TEXT, false),
            (
                SelectedFileWriteOutcome::PermissionDenied,
                PERMISSION_TEXT,
                false,
            ),
            (
                SelectedFileWriteOutcome::Unsupported,
                UNSUPPORTED_TEXT,
                false,
            ),
            (SelectedFileWriteOutcome::Unavailable, OS_ERROR_TEXT, false),
        ] {
            match outcome_feedback(outcome) {
                CopyFeedback::Status(message) if is_status => assert_eq!(message, expected),
                CopyFeedback::Error(message) if !is_status => assert_eq!(message, expected),
                other => panic!("unexpected feedback for {outcome:?}: {other:?}"),
            }
        }
        assert!(!UNCONFIRMED_TEXT.contains("no file"));
        assert!(!WORKER_PANIC_TEXT.contains("no file"));
    }
    #[test]
    fn target_request_and_state_helpers_map_fail_closed() {
        assert_eq!(
            target_error_message(SelectedFileTargetError::UnsupportedExtension),
            EXTENSION_TEXT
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
            assert_eq!(target_error_message(error), PATH_INVALID_TEXT);
        }
        assert_eq!(
            request_error_message(SelectedFileWriteRequestError::BytesTooLong),
            TOO_LARGE_TEXT
        );
        assert_eq!(
            request_error_message(SelectedFileWriteRequestError::ZeroAttempt),
            STATE_CHANGED_TEXT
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
        assert!(STATE_CHANGED_TEXT.contains("not started"));
        assert!(STATE_CHANGED_TEXT.contains("no file was written"));
        // The worker guard has already attempted the write, so even a Created
        // outcome maps to success and never the pre-publish "not started" copy.
        assert_eq!(
            outcome_feedback(SelectedFileWriteOutcome::Created),
            CopyFeedback::Status(SUCCESS_TEXT)
        );
        assert_ne!(SUCCESS_TEXT, STATE_CHANGED_TEXT);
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
        assert_eq!(prompt_success_text(false), PROMPT_SINGLE_SUCCESS_TEXT);
        assert_eq!(prompt_success_text(true), PROMPT_WINDOW_SUCCESS_TEXT);
        assert!(PROMPT_SINGLE_SUCCESS_TEXT.contains("Discard to close or Cancel"));
        assert!(PROMPT_WINDOW_SUCCESS_TEXT.contains("Discard to continue closing"));
        assert_ne!(prompt_success_text(false), prompt_success_text(true));
        assert_ne!(prompt_success_text(false), SUCCESS_TEXT);
        assert_ne!(prompt_success_text(true), SUCCESS_TEXT);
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
            CopyFeedback::Status(SUCCESS_TEXT)
        );
        assert_eq!(
            copy_feedback_for(prompt, false, SelectedFileWriteOutcome::Created),
            CopyFeedback::Status(PROMPT_SINGLE_SUCCESS_TEXT)
        );
        assert_eq!(
            copy_feedback_for(prompt, true, SelectedFileWriteOutcome::Created),
            CopyFeedback::Status(PROMPT_WINDOW_SUCCESS_TEXT)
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
