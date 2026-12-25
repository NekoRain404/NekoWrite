//! Frozen user-visible copy for the note workspace UI.

use nekooffice_localization::MessageId;

pub(crate) const CLEAN_STATUS: MessageId = MessageId::NoteStatusClean;
pub(crate) const DIRTY_STATUS: MessageId = MessageId::NoteStatusDirty;
pub(crate) const CLEAN_BOUND_STATUS: MessageId = MessageId::NoteStatusCleanSaved;
pub(crate) const DIRTY_BOUND_STATUS: MessageId = MessageId::NoteStatusDirtySaved;
pub(crate) const RECONCILING_STATUS: MessageId = MessageId::NoteStatusReconciling;
pub(crate) const COMPOSING_STATUS: MessageId = MessageId::NoteStatusComposing;
pub(crate) const SAVE_LABEL: &str = "Save (disabled)";
pub(crate) const SAVE_AVAILABLE_LABEL: &str = "Save…";
// The TeX editor keeps its original English feedback in this slice; it has no
// localization MessageId.
pub(crate) const TEX_EDIT_ERROR: &str =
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
