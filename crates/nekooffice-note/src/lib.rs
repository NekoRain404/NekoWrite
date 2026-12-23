//! NKO-101/103 in-memory Markdown note source state.
//!
//! Pure domain state: no filesystem, renderer, YAML/Markdown parsing or MDX
//! execution. [`Envelope`] splits a Markdown source into its opaque prefix
//! (UTF-8 BOM and optional leading frontmatter) and editable body, and
//! [`NoteSource`] holds the single in-memory body fact source for a note tab,
//! and [`history`] keeps that tab's bounded body-level undo/redo snapshots.

mod envelope;
pub mod history;
mod source;

pub use envelope::Envelope;
pub use history::{MAX_HISTORY_BYTES, MAX_HISTORY_ENTRIES, RecordOutcome, TextHistory};
pub use source::NoteSource;
