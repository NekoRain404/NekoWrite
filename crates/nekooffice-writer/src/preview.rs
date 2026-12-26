//! Bounded preview value and codec port.

use std::fmt;

use crate::format::MAX_WRITER_PREVIEW_CHARS;

#[derive(Clone, PartialEq, Eq)]
pub struct WriterPreview {
    pub text: String,
    pub truncated: bool,
}

impl fmt::Debug for WriterPreview {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WriterPreview")
            .field("text_len", &self.text.len())
            .field("truncated", &self.truncated)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriterCodecError {
    /// Only the input byte limit or the outer ZIP preflight produce this.
    TooLarge,
    /// Malformed input or a Wordcraft parser-level limit (ODT `Some(Err)` / DOCX `Limit`).
    InvalidDocument,
    /// Encryption was detected; passwords and decryption are never attempted.
    PasswordProtected,
    /// Policy or format refusal.
    Unsupported,
    /// Internal adapter failure, including a caught parser panic.
    Unavailable,
}

pub trait WriterCodecPort: Send + Sync {
    fn preview(
        &self,
        format: crate::DocFileFormat,
        bytes: &[u8],
        max_chars: usize,
    ) -> Result<WriterPreview, WriterCodecError>;
}

pub fn truncate_chars(text: String, max_chars: usize) -> WriterPreview {
    let max_chars = max_chars.min(MAX_WRITER_PREVIEW_CHARS);
    let mut chars = text.chars();
    let mut out = String::new();
    let mut count = 0usize;
    while count < max_chars {
        let Some(character) = chars.next() else {
            return WriterPreview {
                text: out,
                truncated: false,
            };
        };
        out.push(character);
        count += 1;
    }
    let truncated = chars.next().is_some();
    WriterPreview {
        text: out,
        truncated,
    }
}
