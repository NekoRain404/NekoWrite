//! Frozen user-visible copy for the note workspace UI.

pub(crate) const NEW_MD_LABEL: &str = "New Markdown (.md)";
pub(crate) const NEW_MDX_LABEL: &str = "New Markdown (.mdx)";
pub(crate) const EDITOR_LABEL: &str = "Markdown source";
pub(crate) const EDITOR_PLACEHOLDER: &str = "Type Markdown source…";
pub(crate) const CLEAN_STATUS: &str = "No unsaved changes (memory only; not saved)";
pub(crate) const DIRTY_STATUS: &str = "Unsaved changes — memory only, not saved";
pub(crate) const CLEAN_BOUND_STATUS: &str = "No unsaved changes (saved to file).";
pub(crate) const DIRTY_BOUND_STATUS: &str = "Unsaved changes — not saved to file.";
pub(crate) const RECONCILING_STATUS: &str =
    "Save result unconfirmed — saving and closing are blocked.";
pub(crate) const COMPOSING_STATUS: &str = "Composition pending (preedit is not document text)";
pub(crate) const SAVE_LABEL: &str = "Save (disabled)";
pub(crate) const SAVE_AVAILABLE_LABEL: &str = "Save…";
pub(crate) const MEMORY_SOURCE_TITLE: &str = "Memory source (not saved)";
pub(crate) const DOCUMENT_SOURCE_TITLE: &str = "Document source";
pub(crate) const EDIT_ERROR: &str =
    "Edit rejected; the source was restored to the last accepted memory text.";
pub(crate) const NEW_FAILED: &str =
    "Could not open a new memory tab: the in-memory document sequence is exhausted.";
pub(crate) const IME_PENDING: &str =
    "Finish (Enter) or cancel (Esc) the input method composition first.";
pub(crate) const CLOSE_CANCELLED: &str = "Close cancelled — changes kept in memory.";
pub(crate) const TAB_CLOSED: &str = "Tab closed.";
pub(crate) const BLOCKED_CHANGED: &str =
    "Close cannot complete: the document changed while the prompt was open. Nothing was discarded.";
pub(crate) const BLOCKED_WINDOW_RECHECK: &str =
    "Close cannot complete: the window changed while the prompt was open. Nothing was discarded.";
pub(crate) const CLOSE_STALE: &str =
    "That close prompt is no longer current; the current prompt stays open.";
pub(crate) const OPEN_DISK_FILE_LABEL: &str = "Open Markdown file…";
pub(crate) const OPEN_READING_TEXT: &str = "Reading the selected file…";
pub(crate) const OPEN_DISK_NOTICE: &str = "Opened from the original file. Saving in this slice only checks the file and never overwrites it; use Save a copy to create a new file.";
pub(crate) const HOME_MARKDOWN_NOTICE: &str = "Markdown source: create a tab, open a memory copy, or open a Markdown file from disk. Disk sessions only check the file when they save and never overwrite it; use Save a copy to create a new file.";
