//! Independent Writer session state and capture facts.

use std::fmt;
use std::sync::Arc;

use nekooffice_docs::{ActiveView, OpenId, OpenResult, WriterFormat};
use nekooffice_writer::{
    DocFileFormat, MAX_WRITER_FILE_BYTES, MAX_WRITER_PREVIEW_SOURCE_BYTES, MAX_WRITER_PREVIEW_TABS,
};

use super::note_session::NoteSession;
use super::writer_copy::CapturedWriterCopy;
use super::writer_open::{OpenedWriter, WriterOpenError};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct WriterTabState {
    pub(crate) display: u64,
    pub(crate) format: DocFileFormat,
    pub(crate) leaf: String,
    pub(crate) preview: String,
    pub(crate) truncated: bool,
    pub(crate) original: Arc<[u8]>,
}

impl fmt::Debug for WriterTabState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WriterTabState")
            .field("display", &self.display)
            .field("format", &self.format)
            .field("leaf_len", &self.leaf.len())
            .field("preview_len", &self.preview.len())
            .field("truncated", &self.truncated)
            .field("original_len", &self.original.len())
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriterCopyCaptureError {
    NoActiveWriter,
    TabChanged,
    TooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WriterSessionError {
    PromptActive,
    InputPending(OpenId),
    SequenceExhausted,
    LimitReached,
    OpenRejected(OpenResult),
}

impl WriterSessionError {
    pub(crate) fn to_open_error(&self) -> WriterOpenError {
        match self {
            Self::PromptActive | Self::InputPending(_) => WriterOpenError::StateChanged,
            Self::SequenceExhausted => WriterOpenError::SequenceExhausted,
            Self::LimitReached => WriterOpenError::LimitReached,
            Self::OpenRejected(OpenResult::Opened(_)) => WriterOpenError::WorkerFailed,
            Self::OpenRejected(OpenResult::Activated(_))
            | Self::OpenRejected(OpenResult::AlreadyOpen(_))
            | Self::OpenRejected(OpenResult::FormatConflict(_, _, _))
            | Self::OpenRejected(OpenResult::InputPending(_)) => WriterOpenError::StateChanged,
            Self::OpenRejected(OpenResult::CreationNotAllowed(_)) => WriterOpenError::Unsupported,
            Self::OpenRejected(OpenResult::IdentityExhausted) => WriterOpenError::SequenceExhausted,
        }
    }

    pub(crate) fn message_id(&self) -> nekooffice_localization::MessageId {
        self.to_open_error().message_id()
    }
}

impl NoteSession {
    pub(crate) fn open_writer_preview(
        &mut self,
        opened: OpenedWriter,
    ) -> Result<OpenId, WriterSessionError> {
        match self.can_begin_open() {
            Ok(()) => {}
            Err(super::NoteError::PromptActive) => return Err(WriterSessionError::PromptActive),
            Err(super::NoteError::InputPending(open)) => {
                return Err(WriterSessionError::InputPending(open));
            }
            Err(_) => return Err(WriterSessionError::PromptActive),
        }
        let (document_id, next_document, next_display) = match self.next_identity("writer") {
            Ok(value) => value,
            Err(_) => return Err(WriterSessionError::SequenceExhausted),
        };
        let total_original = self
            .writer_tabs
            .values()
            .fold(0usize, |sum, tab| sum.saturating_add(tab.original.len()));
        let next_total = total_original.saturating_add(opened.original.len());
        if self.writer_tabs.len() >= MAX_WRITER_PREVIEW_TABS
            || next_total > MAX_WRITER_PREVIEW_SOURCE_BYTES
        {
            return Err(WriterSessionError::LimitReached);
        }
        if let Some(existing) = self
            .workspace
            .tabs()
            .into_iter()
            .find(|snapshot| snapshot.doc_id == document_id)
        {
            return Err(WriterSessionError::OpenRejected(OpenResult::AlreadyOpen(
                existing.open,
            )));
        }
        match self
            .workspace
            .open_document(document_id, opened.title, WriterFormat::Doc)
        {
            OpenResult::Opened(open) => {
                self.accept_identity(next_document, next_display);
                self.writer_tabs.insert(
                    open,
                    WriterTabState {
                        display: next_display,
                        format: opened.format,
                        leaf: opened.leaf,
                        preview: opened.preview.text,
                        truncated: opened.preview.truncated,
                        original: opened.original,
                    },
                );
                Ok(open)
            }
            OpenResult::InputPending(open) => Err(WriterSessionError::InputPending(open)),
            OpenResult::IdentityExhausted => Err(WriterSessionError::OpenRejected(
                OpenResult::IdentityExhausted,
            )),
            other => Err(WriterSessionError::OpenRejected(other)),
        }
    }

    pub(crate) fn capture_active_writer_copy(
        &self,
    ) -> Result<CapturedWriterCopy, WriterCopyCaptureError> {
        let open = self
            .workspace
            .active_document()
            .ok_or(WriterCopyCaptureError::NoActiveWriter)?;
        let snapshot = self
            .workspace
            .snapshot(open)
            .ok_or(WriterCopyCaptureError::NoActiveWriter)?;
        if snapshot.format != WriterFormat::Doc {
            return Err(WriterCopyCaptureError::NoActiveWriter);
        }
        let tab = self
            .writer_tabs
            .get(&open)
            .ok_or(WriterCopyCaptureError::NoActiveWriter)?;
        if self.prompt.is_some()
            || snapshot.dirty
            || snapshot.input_pending
            || snapshot.reconciling
            || snapshot.target.is_some()
        {
            return Err(WriterCopyCaptureError::TabChanged);
        }
        if tab.original.len() > MAX_WRITER_FILE_BYTES {
            return Err(WriterCopyCaptureError::TooLarge);
        }
        Ok(CapturedWriterCopy {
            open,
            display: tab.display,
            format: tab.format,
            leaf: tab.leaf.clone(),
            bytes: Arc::clone(&tab.original),
        })
    }

    pub(crate) fn writer_copy_dialog_current(&self, open: OpenId) -> bool {
        if self.prompt.is_some() || self.workspace.active() != ActiveView::Document(open) {
            return false;
        }
        let Some(tab) = self.writer_tabs.get(&open) else {
            return false;
        };
        let Some(snapshot) = self.workspace.snapshot(open) else {
            return false;
        };
        snapshot.format == WriterFormat::Doc
            && !snapshot.dirty
            && !snapshot.input_pending
            && !snapshot.reconciling
            && snapshot.target.is_none()
            && tab.original.len() <= MAX_WRITER_FILE_BYTES
    }
}

#[cfg(test)]
#[path = "../../tests/writer_session/mod.rs"]
mod writer_session_tests;
