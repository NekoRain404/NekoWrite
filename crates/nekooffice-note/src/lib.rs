//! NKO-101/103 in-memory Markdown note source state.
//!
//! Pure domain state: no filesystem, renderer, YAML/Markdown parsing or MDX
//! execution. [`Envelope`] splits a Markdown source into its opaque prefix
//! (UTF-8 BOM and optional leading frontmatter) and editable body, and
//! [`NoteSource`] holds the single in-memory body fact source for a note tab.

mod envelope;
mod source;

pub use envelope::Envelope;
pub use source::NoteSource;
