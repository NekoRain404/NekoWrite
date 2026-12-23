//! In-memory note source state for one Markdown/MDX note tab (NKO-101/103).
//!
//! `NoteSource` owns the body fact source for a note. A new note fixes its
//! envelope once from the initial empty string, so any later frontmatter-shaped
//! input stays literal body text and is never hidden as a parsed header.
//! Imported sources keep their captured BOM/frontmatter prefix, and every
//! assembly goes through `Envelope::replace_body` semantics without I/O.

use crate::Envelope;

/// Single in-memory source fact source for one note tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSource {
    envelope: Envelope,
    body: String,
}

impl NoteSource {
    /// Create a new note whose envelope is fixed from the empty string once:
    /// the original is empty with no frontmatter and the body starts empty.
    pub fn blank() -> Self {
        Self {
            envelope: Envelope::read(""),
            body: String::new(),
        }
    }

    /// Capture an existing source and its envelope (BOM, frontmatter and line
    /// ending). The assembled source initially equals `source`.
    pub fn from_source(source: &str) -> Self {
        let envelope = Envelope::read(source);
        let body = envelope.body().to_owned();
        Self { envelope, body }
    }

    /// The current editable body without any envelope prefix.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Replace the current body. Only the body changes; the envelope fixed at
    /// creation stays intact, matching `replace_body` semantics.
    pub fn set_body(&mut self, body: impl Into<String>) {
        self.body = body.into();
    }

    /// The current source assembled from the fixed envelope and current body.
    ///
    /// This is the memory output shown for the note. For a blank note it is
    /// exactly the body, including input that starts with `---`.
    pub fn assembled(&self) -> String {
        self.envelope.replace_body(&self.body)
    }

    /// Assemble `body` against the fixed envelope without changing this note.
    ///
    /// Callers can stage a candidate before acceptance; a rejected candidate
    /// leaves `body()` and `assembled()` untouched.
    pub fn assembled_with(&self, body: &str) -> String {
        self.envelope.replace_body(body)
    }

    /// The exact original source captured at creation; empty for a blank note.
    pub fn original(&self) -> &str {
        self.envelope.original()
    }

    /// True while the assembled source equals the original captured at
    /// creation. A blank note is pristine only while its body is empty.
    pub fn is_pristine(&self) -> bool {
        self.assembled() == self.envelope.original()
    }
}
