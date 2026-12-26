//! The four note commands shared by window shortcuts and the command palette.
//!
//! Catalog entries only describe presentation and read-only admission. The
//! existing NoteUi actions remain the final authority, so the palette cannot
//! drift into a second save, close, search or new-note implementation.

use nekooffice_docs::{ActiveView, Page};
use nekooffice_localization::MessageId;

use super::NoteUi;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoteCommandId {
    NewMd,
    Save,
    CloseTab,
    SearchTabs,
}

impl NoteCommandId {
    pub(crate) const ALL: [Self; 4] = [Self::NewMd, Self::Save, Self::CloseTab, Self::SearchTabs];
    pub(crate) const COUNT: usize = Self::ALL.len();

    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::NewMd => "note.new-md",
            Self::Save => "note.save",
            Self::CloseTab => "note.close-tab",
            Self::SearchTabs => "note.search-tabs",
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::NewMd => "New Markdown (.md)",
            Self::Save => "Save",
            Self::CloseTab => "Close tab",
            Self::SearchTabs => "Search open Markdown tabs",
        }
    }

    pub(crate) const fn label_id(self) -> MessageId {
        match self {
            Self::NewMd => MessageId::NoteCommandNewMd,
            Self::Save => MessageId::NoteCommandSave,
            Self::CloseTab => MessageId::NoteCommandCloseTab,
            Self::SearchTabs => MessageId::NoteCommandSearchTabs,
        }
    }

    pub(crate) const fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::NewMd => &["new", "markdown", "md", "note", "create"],
            Self::Save => &["save", "write"],
            Self::CloseTab => &["close", "tab", "document"],
            Self::SearchTabs => &["search", "find", "tabs", "open"],
        }
    }
}

/// Shared read-only modal admission, in the frozen priority order. It never
/// writes status or clears pending state; callers map `InputPending` to the
/// existing IME status only when they are themselves opening a modal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoteModalBlock {
    Prompt,
    SavePending,
    OpenPending,
    SaveCopyPending,
    HomePanel,
    InputPending,
    Rename,
    TrashPending,
}

pub(crate) fn modal_open_block_untracked(note: &NoteUi) -> Option<NoteModalBlock> {
    if note.prompt_live_untracked() {
        return Some(NoteModalBlock::Prompt);
    }
    if note.trash_reservation_active() {
        return Some(NoteModalBlock::TrashPending);
    }
    if note.save_pending_untracked() {
        return Some(NoteModalBlock::SavePending);
    }
    if note.open_pending.get_untracked() {
        return Some(NoteModalBlock::OpenPending);
    }
    if note.save_copy_pending_untracked() {
        return Some(NoteModalBlock::SaveCopyPending);
    }
    let view = note.view.get_untracked();
    if note.panel_open.get_untracked() && view.active == ActiveView::Page(Page::Home) {
        return Some(NoteModalBlock::HomePanel);
    }
    if view
        .active_doc
        .as_ref()
        .is_some_and(|doc| doc.input_pending)
    {
        return Some(NoteModalBlock::InputPending);
    }
    if note.rename_open.get_untracked().is_some() || note.rename_composing.get_untracked() {
        return Some(NoteModalBlock::Rename);
    }
    None
}

pub(crate) fn command_available_untracked(note: &NoteUi, id: NoteCommandId) -> bool {
    match id {
        // The palette adds the rename subset guard on top of the action's
        // own new_note_shortcut guards, so a rename form is never left under
        // a modal palette.
        NoteCommandId::NewMd => modal_open_block_untracked(note).is_none(),
        NoteCommandId::Save => {
            note.view.get_untracked().active_doc.is_some()
                && note.save_disabled_reason_untracked().is_none()
        }
        // Deliberately narrower than the x/Ctrl+W gates: reconciling stays
        // listed so the authoritative close path can show its existing
        // feedback instead of the palette inventing a new disable rule.
        NoteCommandId::CloseTab => {
            note.view.get_untracked().active_doc.is_some()
                && !note.prompt_live_untracked()
                && !note.trash_reservation_active()
        }
        NoteCommandId::SearchTabs => {
            !note.view.get_untracked().tabs.is_empty() && modal_open_block_untracked(note).is_none()
        }
    }
}

pub(crate) fn available_commands_untracked(note: &NoteUi) -> Vec<NoteCommandId> {
    NoteCommandId::ALL
        .into_iter()
        .filter(|id| command_available_untracked(note, *id))
        .collect()
}

/// Existing window shortcuts and palette execution share this one adapter.
/// It does not pre-filter with palette admission because the authoritative
/// actions own their feedback (for example disabled Ctrl+S still reports its
/// existing reason, and Ctrl+K may open the empty search state).
pub(crate) fn dispatch_command(note: &NoteUi, id: NoteCommandId) {
    if note.trash_reservation_active() {
        note.set_trash_busy_status();
        return;
    }
    match id {
        NoteCommandId::NewMd => note.new_note_shortcut(),
        NoteCommandId::Save => {
            if note.active_writer_untracked() {
                return;
            }
            if note.active_tex_untracked() {
                note.tex_save_shortcut();
            } else {
                note.save_shortcut();
            }
        }
        NoteCommandId::CloseTab => note.close_active_tab(),
        NoteCommandId::SearchTabs => note.open_search(),
    }
}

/// Window-level shortcuts are consumed by a modal but never reach a second
/// modal behind it. Search-tabs keeps its existing repeat-to-focus path.
pub(crate) fn dispatch_keyboard_command(note: &NoteUi, id: NoteCommandId) {
    if note.palette_open.get_untracked() {
        return;
    }
    if note.search_open.get_untracked() && id != NoteCommandId::SearchTabs {
        return;
    }
    if note.active_non_note_untracked()
        && matches!(id, NoteCommandId::NewMd | NoteCommandId::SearchTabs)
    {
        return;
    }
    dispatch_command(note, id);
}
