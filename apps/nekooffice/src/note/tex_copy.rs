//! Pure contracts and UI state for create-only TeX Save a copy.
//!
//! Copy never creates a docs SaveTicket and never rebinds the source tab.
//! `TexCopyUi` is a separate pending/result channel so save feedback and
//! workspace state stay untouched.

use nekooffice_localization::MessageId;
use nekooffice_platform::{
    MAX_SELECTED_FILE_BYTES, SelectedFileCreation, SelectedFileTargetError,
    SelectedFileWriteOutcome, SelectedFileWriteRequestError,
};
use nsh_core::file_dialog::{FileFilter, SaveDialog};
use nsh_core::prelude::*;

use super::note_session_tex_copy::CapturedTexCopy;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TexCopyContext {
    pub(crate) ticket: u64,
    pub(crate) captured: CapturedTexCopy,
    pub(crate) invalidated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TexCopyPhase {
    Idle,
    DialogPending,
    WorkerRunning,
    Result,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TexCopyFeedback {
    Status(MessageId),
    Error(MessageId),
}

impl TexCopyFeedback {
    pub(crate) const fn message(self) -> MessageId {
        match self {
            Self::Status(id) | Self::Error(id) => id,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TexCopyUi {
    pub(crate) phase: Signal<TexCopyPhase>,
    pub(crate) status: Signal<Option<MessageId>>,
    pub(crate) error: Signal<Option<MessageId>>,
    pub(crate) context: Stored<Option<TexCopyContext>>,
    pub(crate) ticket: Signal<Option<u64>>,
}

impl TexCopyUi {
    pub(crate) fn new() -> Self {
        Self {
            phase: signal(TexCopyPhase::Idle),
            status: signal(None::<MessageId>),
            error: signal(None::<MessageId>),
            context: stored(None),
            ticket: signal(None::<u64>),
        }
    }

    pub(crate) fn start_dialog(&self, ticket: u64, captured: CapturedTexCopy) {
        self.ticket.set(Some(ticket));
        self.status.set(None);
        self.error.set(None);
        self.context.with(|slot| {
            *slot = Some(TexCopyContext {
                ticket,
                captured,
                invalidated: false,
            })
        });
        self.phase.set(TexCopyPhase::DialogPending);
    }

    pub(crate) fn clear_result(&self) {
        self.context.with(|slot| *slot = None);
        self.ticket.set(None);
        self.status.set(None);
        self.error.set(None);
        self.phase.set(TexCopyPhase::Idle);
    }
}

pub(crate) fn tex_copy_dialog() -> SaveDialog {
    SaveDialog::new()
        .title("Save a copy")
        .button_label("Save a copy")
        .file_name("Untitled.tex")
        .filter(FileFilter::new("LaTeX", ["tex"]))
}

pub(crate) fn tex_copy_bytes_within_limit(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_SELECTED_FILE_BYTES
}

pub(crate) fn tex_copy_target_error(error: SelectedFileTargetError) -> MessageId {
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
        | SelectedFileTargetError::InvalidLeafEncoding => MessageId::TexCopyNotStarted,
    }
}

/// Pure mapping for defensive request errors. Production flow cannot exceed
/// the shared 8 MiB limit and tickets are non-zero; constructor/unit tests
/// cover these branches only.
pub(crate) fn tex_copy_request_error(_error: SelectedFileWriteRequestError) -> TexCopyFeedback {
    TexCopyFeedback::Error(MessageId::TexCopyNotStarted)
}

pub(crate) fn tex_copy_capture_feedback(
    error: super::note_session_tex_copy::TexCopyCaptureError,
) -> Option<TexCopyFeedback> {
    use super::note_session_tex_copy::TexCopyCaptureError;
    match error {
        TexCopyCaptureError::NoActiveDocument => None,
        TexCopyCaptureError::PromptActive
        | TexCopyCaptureError::InputPending
        | TexCopyCaptureError::Reconciling
        | TexCopyCaptureError::TooLarge => {
            Some(TexCopyFeedback::Error(MessageId::TexCopyNotStarted))
        }
    }
}

pub(crate) fn tex_copy_worker_feedback(
    ticket: u64,
    result: Result<(u64, SelectedFileCreation), ()>,
) -> TexCopyFeedback {
    match result {
        Ok((worker_ticket, creation)) if worker_ticket == ticket => {
            if creation.created_baseline().is_some() {
                return TexCopyFeedback::Status(MessageId::TexCopySaved);
            }
            match creation.not_created_outcome() {
                Some(SelectedFileWriteOutcome::Cancelled) => {
                    TexCopyFeedback::Error(MessageId::TexCopyCancelled)
                }
                Some(SelectedFileWriteOutcome::TargetExists) => {
                    TexCopyFeedback::Error(MessageId::TexSaveExists)
                }
                Some(SelectedFileWriteOutcome::Unconfirmed)
                | Some(SelectedFileWriteOutcome::Created)
                | None => TexCopyFeedback::Error(MessageId::TexCopyUnknown),
                Some(_) => TexCopyFeedback::Error(MessageId::TexCopyNotCreated),
            }
        }
        _ => TexCopyFeedback::Error(MessageId::TexCopyUnknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use nekooffice_platform::{
        CancelFlag, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
        SelectedFileWriteRequest,
    };

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn real_baseline() -> nekooffice_platform::CreatedFileBaseline {
        let base = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../apps/desktop/src-tauri/target")
            })
            .join("nko-tex-copy-unit");
        std::fs::create_dir_all(&base).expect("base dir");
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).expect("mode");
        let path = base.join(format!(
            "baseline-{}-{}.tex",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let target = SelectedFileTarget::new_tex(path.as_os_str().to_os_string()).expect("target");
        let request = SelectedFileWriteRequest::new(target, b"x".to_vec(), 1).expect("request");
        let creation =
            LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
        let baseline = creation.created_baseline().cloned().expect("baseline");
        let _ = std::fs::remove_file(path);
        baseline
    }

    #[test]
    fn dialog_shape_is_frozen() {
        let dialog = tex_copy_dialog();
        assert_eq!(dialog.title.as_deref(), Some("Save a copy"));
        assert_eq!(dialog.button_label.as_deref(), Some("Save a copy"));
        assert_eq!(dialog.file_name.as_deref(), Some("Untitled.tex"));
        assert_eq!(dialog.filters.len(), 1);
        assert_eq!(dialog.filters[0].name, "LaTeX");
        assert_eq!(dialog.filters[0].extensions, vec!["tex"]);
    }

    #[test]
    fn target_errors_map_exactly() {
        assert_eq!(
            tex_copy_target_error(SelectedFileTargetError::UnsupportedExtension),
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
            assert_eq!(tex_copy_target_error(error), MessageId::TexCopyNotStarted);
        }
    }

    #[test]
    fn byte_boundary_and_defensive_request_errors_are_exact() {
        // Constructor/pure-helper tests only: a valid TexSource cannot exceed
        // the shared 8 MiB limit and tickets never reach ZeroAttempt in UI.
        assert!(tex_copy_bytes_within_limit(&vec![
            0u8;
            MAX_SELECTED_FILE_BYTES
        ]));
        assert_eq!(MAX_SELECTED_FILE_BYTES, nekooffice_tex::MAX_SOURCE_BYTES);
        let too_long = SelectedFileWriteRequest::new(
            SelectedFileTarget::new_tex("/tmp/too-long.tex").expect("target"),
            vec![0u8; MAX_SELECTED_FILE_BYTES + 1],
            1,
        )
        .expect_err("too long");
        assert_eq!(
            tex_copy_request_error(too_long),
            TexCopyFeedback::Error(MessageId::TexCopyNotStarted)
        );
        let zero = SelectedFileWriteRequest::new(
            SelectedFileTarget::new_tex("/tmp/zero.tex").expect("target"),
            Vec::new(),
            0,
        )
        .expect_err("zero");
        assert_eq!(
            tex_copy_request_error(zero),
            TexCopyFeedback::Error(MessageId::TexCopyNotStarted)
        );
        assert!(!tex_copy_bytes_within_limit(&vec![
            0u8;
            MAX_SELECTED_FILE_BYTES
                + 1
        ]));
    }

    #[test]
    fn worker_outcomes_map_without_claiming_impossible_creation() {
        let saved =
            tex_copy_worker_feedback(4, Ok((4, SelectedFileCreation::created(real_baseline()))));
        assert_eq!(saved, TexCopyFeedback::Status(MessageId::TexCopySaved));
        for (outcome, expected) in [
            (
                SelectedFileWriteOutcome::Cancelled,
                TexCopyFeedback::Error(MessageId::TexCopyCancelled),
            ),
            (
                SelectedFileWriteOutcome::TargetExists,
                TexCopyFeedback::Error(MessageId::TexSaveExists),
            ),
            (
                SelectedFileWriteOutcome::Unconfirmed,
                TexCopyFeedback::Error(MessageId::TexCopyUnknown),
            ),
            (
                SelectedFileWriteOutcome::TargetConflict,
                TexCopyFeedback::Error(MessageId::TexCopyNotCreated),
            ),
            (
                SelectedFileWriteOutcome::Failed,
                TexCopyFeedback::Error(MessageId::TexCopyNotCreated),
            ),
            (
                SelectedFileWriteOutcome::ParentMissing,
                TexCopyFeedback::Error(MessageId::TexCopyNotCreated),
            ),
            (
                SelectedFileWriteOutcome::ParentNotDirectory,
                TexCopyFeedback::Error(MessageId::TexCopyNotCreated),
            ),
            (
                SelectedFileWriteOutcome::UnsafePath,
                TexCopyFeedback::Error(MessageId::TexCopyNotCreated),
            ),
            (
                SelectedFileWriteOutcome::PermissionDenied,
                TexCopyFeedback::Error(MessageId::TexCopyNotCreated),
            ),
            (
                SelectedFileWriteOutcome::Unsupported,
                TexCopyFeedback::Error(MessageId::TexCopyNotCreated),
            ),
            (
                SelectedFileWriteOutcome::Unavailable,
                TexCopyFeedback::Error(MessageId::TexCopyNotCreated),
            ),
        ] {
            assert_eq!(
                tex_copy_worker_feedback(4, Ok((4, SelectedFileCreation::not_created(outcome)))),
                expected,
                "{outcome:?}"
            );
        }
        assert_eq!(
            tex_copy_worker_feedback(
                4,
                Ok((
                    4,
                    SelectedFileCreation::not_created(SelectedFileWriteOutcome::Created)
                ))
            ),
            TexCopyFeedback::Error(MessageId::TexCopyUnknown)
        );
        assert_eq!(
            tex_copy_worker_feedback(4, Err(())),
            TexCopyFeedback::Error(MessageId::TexCopyUnknown)
        );
        assert_eq!(
            tex_copy_worker_feedback(4, Ok((5, SelectedFileCreation::created(real_baseline())))),
            TexCopyFeedback::Error(MessageId::TexCopyUnknown)
        );
    }
}
