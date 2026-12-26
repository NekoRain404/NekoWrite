//! NKO-401-W0: read-only DOCX/ODT plain-text preview codec.
//!
//! This crate only converts explicitly supplied bytes into a bounded plain-text
//! preview. It never writes documents, touches the filesystem, starts processes,
//! or calls the network. All user-visible copy is mapped by the app.

mod format;
mod preview;
mod wordcraft_codec;
mod zip_preflight;

pub use format::{
    DocFileFormat, MAX_WRITER_FILE_BYTES, MAX_WRITER_PREVIEW_CHARS,
    MAX_WRITER_PREVIEW_SOURCE_BYTES, MAX_WRITER_PREVIEW_TABS,
    MAX_WRITER_ZIP_CENTRAL_DIRECTORY_BYTES, MAX_WRITER_ZIP_ENTRIES, MAX_WRITER_ZIP_ENTRY_BYTES,
    MAX_WRITER_ZIP_NAME_BYTES, MAX_WRITER_ZIP_TOTAL_BYTES,
};
pub use preview::{WriterCodecError, WriterCodecPort, WriterPreview, truncate_chars};
pub use wordcraft_codec::WordcraftCodec;
#[doc(hidden)]
pub use zip_preflight::check as preflight_zip;
