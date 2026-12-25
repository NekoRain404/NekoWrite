//! Shared Escape owner snapshot and predicate for Settings and close prompts.

/// Higher-layer owners that consume Escape before Settings or a close prompt.
/// Deliberately excludes Home, the prompt itself and focus policy: those stay
/// with each caller so the shared list has one meaning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EscapeOwners {
    pub(crate) search_open: bool,
    pub(crate) search_composing: bool,
    pub(crate) palette_open: bool,
    pub(crate) palette_composing: bool,
    pub(crate) rename_open: bool,
    pub(crate) rename_composing: bool,
    pub(crate) any_tab_input_pending: bool,
    pub(crate) save_pending: bool,
    pub(crate) save_copy_pending: bool,
    pub(crate) open_pending: bool,
    pub(crate) history_open: bool,
    pub(crate) history_restore_pending: bool,
    pub(crate) trash_confirm_move: bool,
    pub(crate) trash_confirm_delete: bool,
    pub(crate) trash_dirty: bool,
    pub(crate) trash_reservation_active: bool,
    pub(crate) trash_panel_busy: bool,
}

pub(crate) fn escape_higher_owner_active(owners: EscapeOwners) -> bool {
    owners.search_open
        || owners.search_composing
        || owners.palette_open
        || owners.palette_composing
        || owners.rename_open
        || owners.rename_composing
        || owners.any_tab_input_pending
        || owners.save_pending
        || owners.save_copy_pending
        || owners.open_pending
        || owners.history_open
        || owners.history_restore_pending
        || owners.trash_confirm_move
        || owners.trash_confirm_delete
        || owners.trash_dirty
        || owners.trash_reservation_active
        || owners.trash_panel_busy
}
