//! Bounded parsing for an explicitly picked Writer file.
//!
//! Only picker status, leaf presentation, format and exact original bytes are
//! handled here; document parsing stays in the background worker and codec.

use std::ffi::OsStr;
use std::fmt;
use std::sync::Arc;

use nekooffice_localization::MessageId;
use nekooffice_migration::escape_inventory_display;
use nekooffice_writer::{DocFileFormat, MAX_WRITER_FILE_BYTES, WriterCodecError, WriterPreview};
use nsh_core::file_dialog::FileFilter;
use nsh_core::picker::{FilePickRequest, PickedFile, PickedStatus};

pub(crate) const MAX_WRITER_LEAF_BYTES: usize = 255;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct OpenedWriter {
    pub(crate) title: String,
    pub(crate) leaf: String,
    pub(crate) format: DocFileFormat,
    pub(crate) preview: WriterPreview,
    pub(crate) original: Arc<[u8]>,
}

impl fmt::Debug for OpenedWriter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OpenedWriter")
            .field("title_len", &self.title.len())
            .field("leaf_len", &self.leaf.len())
            .field("format", &self.format)
            .field("preview", &self.preview)
            .field("original_len", &self.original.len())
            .finish()
    }
}

#[derive(Clone)]
pub(crate) struct PickedWriter {
    pub(crate) title: String,
    pub(crate) leaf: String,
    pub(crate) format: DocFileFormat,
    pub(crate) original: Arc<[u8]>,
}

impl fmt::Debug for PickedWriter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PickedWriter")
            .field("title_len", &self.title.len())
            .field("leaf_len", &self.leaf.len())
            .field("format", &self.format)
            .field("original_len", &self.original.len())
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriterOpenError {
    TooLarge,
    UnsupportedExtension,
    Unreadable,
    InvalidDocument,
    PasswordProtected,
    Unsupported,
    StateChanged,
    Cancelled,
    TicketExhausted,
    SequenceExhausted,
    LimitReached,
    WorkerFailed,
    CodecUnavailable,
}

impl WriterOpenError {
    pub(crate) const fn message_id(self) -> MessageId {
        match self {
            Self::TooLarge => MessageId::WriterOpenTooLarge,
            Self::UnsupportedExtension => MessageId::WriterOpenUnsupported,
            Self::Unreadable => MessageId::WriterOpenFailed,
            Self::InvalidDocument => MessageId::WriterOpenInvalid,
            Self::PasswordProtected => MessageId::WriterOpenPasswordProtected,
            Self::Unsupported | Self::CodecUnavailable | Self::WorkerFailed => {
                MessageId::WriterOpenFailed
            }
            Self::StateChanged => MessageId::WriterOpenStateChanged,
            Self::Cancelled => MessageId::WriterOpenCancelled,
            Self::TicketExhausted | Self::SequenceExhausted => MessageId::WriterOpenExhausted,
            Self::LimitReached => MessageId::WriterOpenLimitReached,
        }
    }
}

impl From<WriterCodecError> for WriterOpenError {
    fn from(error: WriterCodecError) -> Self {
        match error {
            WriterCodecError::TooLarge => Self::TooLarge,
            WriterCodecError::InvalidDocument => Self::InvalidDocument,
            WriterCodecError::PasswordProtected => Self::PasswordProtected,
            WriterCodecError::Unsupported => Self::Unsupported,
            WriterCodecError::Unavailable => Self::CodecUnavailable,
        }
    }
}

pub(crate) fn open_writer_pick_request() -> FilePickRequest {
    FilePickRequest::new(false, 1)
        .filter(FileFilter::new("DOCX/ODT", ["docx", "odt"]))
        .max_size(MAX_WRITER_FILE_BYTES as u64)
}

fn last_component(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or("")
}

fn valid_leaf(leaf: &str) -> bool {
    !leaf.is_empty()
        && leaf.len() <= MAX_WRITER_LEAF_BYTES
        && !leaf.contains('\0')
        && DocFileFormat::from_leaf(leaf).is_some()
}

fn classify_status(read: bool, too_large: bool) -> Result<(), WriterOpenError> {
    if read {
        Ok(())
    } else if too_large {
        Err(WriterOpenError::TooLarge)
    } else {
        Err(WriterOpenError::Unreadable)
    }
}

pub(crate) fn parse_picked_writer(file: &PickedFile) -> Result<PickedWriter, WriterOpenError> {
    classify_status(
        file.status == PickedStatus::Read,
        file.status == PickedStatus::TooLarge,
    )?;
    let raw_leaf = last_component(&file.name);
    if !valid_leaf(raw_leaf) {
        return Err(WriterOpenError::UnsupportedExtension);
    }
    let Some(format) = DocFileFormat::from_leaf(raw_leaf) else {
        return Err(WriterOpenError::UnsupportedExtension);
    };
    let bytes = file.data.bytes();
    let bytes_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if file.len > MAX_WRITER_FILE_BYTES as u64 || bytes_len > MAX_WRITER_FILE_BYTES as u64 {
        return Err(WriterOpenError::TooLarge);
    }
    Ok(PickedWriter {
        title: escape_inventory_display(OsStr::new(raw_leaf)),
        leaf: raw_leaf.to_owned(),
        format,
        original: Arc::from(bytes.to_vec()),
    })
}
