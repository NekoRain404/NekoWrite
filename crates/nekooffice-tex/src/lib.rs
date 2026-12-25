//! In-memory, byte-preserving source for a LaTeX tab.
//!
//! This crate owns bytes and editor-view mapping only. It does not parse TeX,
//! interpret Markdown, touch storage or own document revisions.

mod history;
mod pieces;
mod source;

pub use source::{
    EditOutcome, EditRefusal, MAX_SOURCE_BYTES, MAX_UNDO_BYTES, MAX_UNDO_ENTRIES, MAX_VIEW_SCALARS,
    TexOpenError, TexSource,
};
