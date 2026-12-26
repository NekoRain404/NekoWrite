//! Pure contracts, frozen mappings and UI state for Writer Save a copy.
//!
//! Copy never creates a docs SaveTicket and never rebinds the Writer tab.
//! `WriterCopyUi` is an independent pending/result channel so Note/TeX save
//! feedback and workspace state stay untouched.

use std::fmt;
use std::sync::Arc;

use nekooffice_docs::OpenId;
use nekooffice_localization::MessageId;
use nekooffice_platform::{
    MAX_SELECTED_FILE_BYTES, SelectedFileCreation, SelectedFileTargetError,
    SelectedFileWriteOutcome, SelectedFileWriteRequestError,
};
use nekooffice_writer::DocFileFormat;
use nsh_core::file_dialog::{FileFilter, SaveDialog};
use nsh_core::prelude::*;

use super::NoteUi;
use super::writer_session::WriterCopyCaptureError;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct CapturedWriterCopy {
    pub(crate) open: OpenId,
    pub(crate) display: u64,
    pub(crate) format: DocFileFormat,
    pub(crate) leaf: String,
    pub(crate) bytes: Arc<[u8]>,
}

impl fmt::Debug for CapturedWriterCopy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CapturedWriterCopy")
            .field("open", &self.open)
            .field("display", &self.display)
            .field("format", &self.format)
            .field("leaf_len", &self.leaf.len())
            .field("bytes_len", &self.bytes.len())
            .finish()
    }
}

#[derive(Clone)]
pub(crate) struct WriterCopyContext {
    pub(crate) ticket: u64,
    pub(crate) captured: CapturedWriterCopy,
    pub(crate) target: Option<nekooffice_platform::SelectedFileTarget>,
    pub(crate) invalidated: bool,
}

impl fmt::Debug for WriterCopyContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WriterCopyContext")
            .field("ticket", &self.ticket)
            .field("captured", &self.captured)
            .field("target", &self.target)
            .field("invalidated", &self.invalidated)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriterCopyPhase {
    Idle,
    DialogPending,
    WorkerRunning,
    Result,
}

#[derive(Clone, Copy)]
pub(crate) struct WriterCopyUi {
    pub(crate) phase: Signal<WriterCopyPhase>,
    pub(crate) status: Signal<Option<MessageId>>,
    pub(crate) error: Signal<Option<MessageId>>,
    pub(crate) context: Stored<Option<WriterCopyContext>>,
    pub(crate) ticket: Signal<Option<u64>>,
}

impl WriterCopyUi {
    pub(crate) fn new() -> Self {
        Self {
            phase: signal(WriterCopyPhase::Idle),
            status: signal(None::<MessageId>),
            error: signal(None::<MessageId>),
            context: stored(None),
            ticket: signal(None::<u64>),
        }
    }

    pub(crate) fn start_dialog(&self, ticket: u64, captured: CapturedWriterCopy) {
        self.ticket.set(Some(ticket));
        self.status.set(None);
        self.error.set(None);
        self.context.with(|slot| {
            *slot = Some(WriterCopyContext {
                ticket,
                captured,
                target: None,
                invalidated: false,
            })
        });
        self.phase.set(WriterCopyPhase::DialogPending);
    }

    pub(crate) fn clear_result(&self) {
        self.context.with(|slot| *slot = None);
        self.ticket.set(None);
        self.status.set(None);
        self.error.set(None);
        self.phase.set(WriterCopyPhase::Idle);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriterCopyFeedback {
    Status(MessageId),
    Error(MessageId),
}

impl WriterCopyFeedback {
    pub(crate) const fn message(self) -> MessageId {
        match self {
            Self::Status(id) | Self::Error(id) => id,
        }
    }
}

pub(crate) fn writer_copy_dialog(format: DocFileFormat, leaf: &str) -> SaveDialog {
    let (label, extensions): (&'static str, [&'static str; 1]) = match format {
        DocFileFormat::Docx => ("DOCX", ["docx"]),
        DocFileFormat::Odt => ("ODT", ["odt"]),
    };
    SaveDialog::new()
        .title("Save a copy")
        .button_label("Save a copy")
        .file_name(leaf.to_owned())
        .filter(FileFilter::new(label, extensions))
}

pub(crate) fn writer_copy_bytes_within_limit(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_SELECTED_FILE_BYTES
}

pub(crate) fn writer_copy_target_error(error: SelectedFileTargetError) -> MessageId {
    match error {
        SelectedFileTargetError::UnsupportedExtension => MessageId::WriterCopyWrongType,
        SelectedFileTargetError::Empty
        | SelectedFileTargetError::NulByte
        | SelectedFileTargetError::Relative
        | SelectedFileTargetError::RootPath
        | SelectedFileTargetError::TrailingSeparator
        | SelectedFileTargetError::EmptySegment
        | SelectedFileTargetError::CurrentDirectory
        | SelectedFileTargetError::ParentDirectory
        | SelectedFileTargetError::LeafTooLong
        | SelectedFileTargetError::InvalidLeafEncoding => MessageId::WriterCopyNotStarted,
    }
}

pub(crate) fn writer_copy_request_error(
    _error: SelectedFileWriteRequestError,
) -> WriterCopyFeedback {
    WriterCopyFeedback::Error(MessageId::WriterCopyNotStarted)
}

pub(crate) fn writer_copy_capture_feedback(
    _error: WriterCopyCaptureError,
) -> Option<WriterCopyFeedback> {
    Some(WriterCopyFeedback::Error(MessageId::WriterCopyNotStarted))
}

impl NoteUi {
    pub(crate) fn writer_copy_phase(&self) -> WriterCopyPhase {
        self.writer_copy.with(|ui| ui.phase.get())
    }

    pub(crate) fn writer_copy_pending(&self) -> bool {
        matches!(
            self.writer_copy_phase(),
            WriterCopyPhase::DialogPending | WriterCopyPhase::WorkerRunning
        )
    }

    pub(crate) fn writer_copy_pending_untracked(&self) -> bool {
        self.writer_copy.with(|ui| {
            matches!(
                ui.phase.get_untracked(),
                WriterCopyPhase::DialogPending | WriterCopyPhase::WorkerRunning
            )
        })
    }

    pub(crate) fn writer_copy_available_inner(&self, untracked: bool) -> bool {
        // Shared guards only disable the button, matching TeX copy. A click that
        // races the guard is a silent no-op in `begin_writer_copy`; the only
        // guard failure that carries `WriterCopyBlocked` is the lease race at
        // dialog completion (see `finish_writer_copy_dialog`).
        let active = if untracked {
            self.view.get_untracked().active_writer
        } else {
            self.view.get().active_writer
        };
        if active.is_none() {
            return false;
        }
        let save_pending = if untracked {
            self.save_pending_untracked()
        } else {
            self.save_pending()
        };
        if save_pending {
            return false;
        }
        if untracked {
            !(self.prompt_live_untracked()
                || self.open_pending.get_untracked()
                || self.save_copy_pending_untracked()
                || self.history_restore_pending.get_untracked()
                || self.trash_reservation_active()
                || self.trash_panel_busy_untracked()
                || self.file_lease_busy_untracked())
        } else {
            !(self.prompt_live()
                || self.open_pending.get()
                || self.save_copy_pending()
                || self.history_restore_pending.get()
                || !self.trash_reservations.get().is_empty()
                || self.trash_panel_busy()
                || self.file_lease_busy())
        }
    }

    pub(crate) fn writer_copy_available(&self) -> bool {
        self.writer_copy_available_inner(false)
    }

    pub(crate) fn writer_copy_available_untracked(&self) -> bool {
        self.writer_copy_available_inner(true)
    }

    pub(crate) fn writer_copy_status_id(&self) -> Option<MessageId> {
        self.writer_copy.with(|ui| ui.status.get())
    }

    pub(crate) fn writer_copy_error_id(&self) -> Option<MessageId> {
        self.writer_copy.with(|ui| ui.error.get())
    }
}

pub(crate) fn writer_copy_worker_feedback(
    ticket: u64,
    result: Result<(u64, SelectedFileCreation), ()>,
) -> WriterCopyFeedback {
    match result {
        Ok((worker_ticket, creation)) if worker_ticket == ticket => {
            if creation.created_baseline().is_some() {
                return WriterCopyFeedback::Status(MessageId::WriterCopySaved);
            }
            match creation.not_created_outcome() {
                Some(SelectedFileWriteOutcome::TargetExists) => {
                    WriterCopyFeedback::Error(MessageId::WriterCopyExists)
                }
                Some(SelectedFileWriteOutcome::Cancelled) => {
                    WriterCopyFeedback::Status(MessageId::WriterCopyCancelled)
                }
                Some(SelectedFileWriteOutcome::Unconfirmed)
                | Some(SelectedFileWriteOutcome::Created)
                | None => WriterCopyFeedback::Error(MessageId::WriterCopyUnknown),
                Some(_) => WriterCopyFeedback::Error(MessageId::WriterCopyNotCreated),
            }
        }
        _ => WriterCopyFeedback::Error(MessageId::WriterCopyUnknown),
    }
}
