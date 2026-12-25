//! In-memory, byte-preserving source for a LaTeX tab.
//!
//! This crate owns bytes and editor-view mapping only. It does not parse TeX,
//! interpret Markdown, touch storage or own document revisions.

mod history;
mod outline;
mod pieces;
mod project;
mod source;

pub use outline::{
    MAX_OUTLINE_ENTRIES, MAX_OUTLINE_LABEL_SCALARS, OutlineEntry, OutlineKind, TexOutline, outline,
};
pub use project::{
    ProjectConfig, ProjectConfigError, ProjectProvider, ProjectRelativePath,
    ProjectRelativePathError, parse_project_config,
};
pub use source::{
    EditOutcome, EditRefusal, MAX_SOURCE_BYTES, MAX_UNDO_BYTES, MAX_UNDO_ENTRIES, MAX_VIEW_SCALARS,
    TexOpenError, TexSource,
};
