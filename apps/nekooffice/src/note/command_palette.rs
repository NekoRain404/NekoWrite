//! Command palette lifecycle, stable selection and stale-safe execution.
//!
//! The palette owns only presentation state. Admission and actions live in
//! `note_commands.rs`; every execution rechecks the current read-only state
//! before closing, and delayed UI callbacks are rejected by generation.

mod copy;
#[cfg(test)]
mod locale_tests;
mod matcher;
#[cfg(test)]
mod tests;
mod view;

pub(crate) use copy::PaletteNotice;
pub(crate) use view::command_palette;

use nekooffice_docs::{ActiveView, Page};
use nsh_core::prelude::*;

use super::note_commands::{
    NoteCommandId, NoteModalBlock, available_commands_untracked, dispatch_command,
    modal_open_block_untracked,
};
use super::{IME_PENDING, NoteUi, SavePhase};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PaletteFocusSource {
    #[default]
    Document,
    Home,
    Templates,
}

#[derive(Clone, Copy)]
enum PaletteFocusDestination {
    EditorOrPage,
    CloseDestination,
}

impl NoteUi {
    pub(crate) fn open_palette_shortcut(&self) {
        if self.trash_reservation_active() {
            self.set_trash_busy_status();
            return;
        }
        if self.history_restore_pending.get_untracked() {
            return;
        }
        if self.palette_open.get_untracked() {
            self.palette_input_ref.focus();
            if !self.palette_composing.get_untracked() {
                let end = self
                    .palette_query
                    .with(|query| query.encode_utf16().count() as u32);
                self.palette_input_ref.set_selection(0, end);
            }
            return;
        }
        if self.palette_executing.get_untracked() || self.search_open.get_untracked() {
            return;
        }
        match modal_open_block_untracked(self) {
            Some(NoteModalBlock::InputPending) => {
                self.status.set(Some(IME_PENDING.to_owned()));
                return;
            }
            Some(_) => return,
            None => {}
        }
        self.palette_generation
            .update(|generation| *generation = generation.wrapping_add(1));
        self.palette_query.set(String::new());
        self.palette_composing.set(false);
        self.palette_notice.set(None);
        self.palette_selected.set(None);
        self.palette_executing.set(false);
        self.palette_after_save_generation.replace(None);
        let source = match self.view.get_untracked().active {
            ActiveView::Document(_) => PaletteFocusSource::Document,
            ActiveView::Page(Page::Home) => PaletteFocusSource::Home,
            ActiveView::Page(Page::Templates) => PaletteFocusSource::Templates,
        };
        self.palette_return_source.replace(source);
        self.repair_palette_selection();
        self.palette_open.set(true);
    }

    pub(crate) fn cancel_palette(&self) {
        if !self.palette_open.get_untracked()
            || self.palette_composing.get_untracked()
            || self.palette_executing.get_untracked()
        {
            return;
        }
        let generation = self.palette_generation.get_untracked().wrapping_add(1);
        self.palette_generation.set(generation);
        self.dismiss_palette_fields();
        let note = *self;
        nsh_core::element::after_render(move || note.restore_palette_focus(generation));
    }

    pub(crate) fn close_palette_for_window(&self) {
        if !self.palette_open.get_untracked() {
            return;
        }
        self.palette_generation
            .update(|generation| *generation = generation.wrapping_add(1));
        self.dismiss_palette_fields();
    }

    fn dismiss_palette_fields(&self) {
        self.palette_open.set(false);
        self.palette_query.set(String::new());
        self.palette_composing.set(false);
        self.palette_notice.set(None);
        self.palette_selected.set(None);
    }

    pub(crate) fn palette_query_changed(&self, raw: &str) {
        if !self.palette_open.get_untracked() {
            return;
        }
        let query = matcher::clamp_query(raw);
        if query == self.palette_query.get_untracked() {
            return;
        }
        self.palette_query.set(query);
        self.palette_notice.set(None);
        self.palette_generation
            .update(|generation| *generation = generation.wrapping_add(1));
        self.repair_palette_selection();
    }

    pub(crate) fn palette_composition_changed(&self, composing: bool) {
        if self.palette_open.get_untracked() {
            self.palette_composing.set(composing);
        }
    }

    pub(crate) fn move_palette_selection(&self, delta: i32) {
        if !self.palette_open.get_untracked() || self.palette_composing.get_untracked() {
            return;
        }
        self.repair_palette_selection();
        let visible = self.palette_visible_commands();
        if visible.is_empty() {
            self.palette_selected.set(None);
            self.palette_input_ref.focus();
            return;
        }
        let selected = self.palette_selected.get_untracked();
        let current = selected
            .and_then(|id| visible.iter().position(|candidate| *candidate == id))
            .unwrap_or(0);
        let next = if delta < 0 {
            current.saturating_sub(1)
        } else {
            (current + 1).min(visible.len() - 1)
        };
        self.palette_selected.set(Some(visible[next]));
        self.palette_notice.set(None);
        self.palette_input_ref.focus();
    }

    pub(crate) fn activate_palette_submit(&self) {
        if !self.palette_open.get_untracked()
            || self.palette_composing.get_untracked()
            || self.palette_executing.get_untracked()
        {
            return;
        }
        let Some(id) = self.palette_selected.get_untracked() else {
            return;
        };
        let generation = self.palette_generation.get_untracked();
        self.execute_palette_command(id, generation);
    }

    pub(crate) fn activate_palette_item(&self, id: NoteCommandId, captured_generation: u64) {
        if !self.palette_open.get_untracked()
            || self.palette_composing.get_untracked()
            || self.palette_executing.get_untracked()
        {
            return;
        }
        self.execute_palette_command(id, captured_generation);
    }

    fn execute_palette_command(&self, id: NoteCommandId, captured_generation: u64) {
        if self.trash_reservation_active() {
            self.set_trash_busy_status();
            return;
        }
        if !self.palette_open.get_untracked()
            || self.palette_composing.get_untracked()
            || self.palette_executing.get_untracked()
            || self.palette_generation.get_untracked() != captured_generation
        {
            return;
        }
        let available = available_commands_untracked(self);
        let visible = matcher::filter_commands(&available, &self.palette_query.get_untracked());
        if !available.contains(&id) || !visible.contains(&id) {
            // Rebuild from the current snapshot and select the first survivor
            // instead of leaving an old index pointing at a neighbour.
            if self.palette_selected.get_untracked() == Some(id) {
                self.palette_selected.set(None);
            }
            self.repair_palette_selection();
            self.palette_notice.set(Some(copy::PaletteNotice::Stale));
            self.palette_input_ref.focus();
            return;
        }
        let execute_generation = captured_generation.wrapping_add(1);
        self.palette_generation.set(execute_generation);
        self.palette_execute_generation.replace(execute_generation);
        self.palette_executing.set(true);
        self.dismiss_palette_fields();

        let before = self.view.get_untracked();
        dispatch_command(self, id);
        let after = self.view.get_untracked();
        let save_dialog_pending = id == NoteCommandId::Save
            && self.save_phase.get_untracked() == SavePhase::DialogPending;
        if id == NoteCommandId::Save {
            if save_dialog_pending {
                self.palette_after_save_generation
                    .replace(Some(execute_generation));
            } else {
                self.palette_after_save_generation.replace(None);
            }
        }
        let destination = match id {
            NoteCommandId::NewMd => Some(PaletteFocusDestination::EditorOrPage),
            NoteCommandId::Save => {
                (!save_dialog_pending).then_some(PaletteFocusDestination::EditorOrPage)
            }
            NoteCommandId::CloseTab => {
                if after.prompt.is_some() {
                    None
                } else if after.active != before.active || after.tabs.len() != before.tabs.len() {
                    Some(PaletteFocusDestination::CloseDestination)
                } else {
                    Some(PaletteFocusDestination::EditorOrPage)
                }
            }
            NoteCommandId::SearchTabs => None,
        };
        if let Some(destination) = destination {
            let note = *self;
            nsh_core::element::after_render(move || {
                if note.palette_open.get_untracked()
                    || note.palette_generation.get_untracked() != execute_generation
                    || note.palette_execute_generation.get() != execute_generation
                {
                    return;
                }
                match destination {
                    PaletteFocusDestination::EditorOrPage => note.focus_editor_or_page(),
                    PaletteFocusDestination::CloseDestination => {
                        let _ = note.focus_active_tab_or_page();
                    }
                }
            });
        }
        self.palette_executing.set(false);
    }

    pub(crate) fn repair_palette_selection(&self) {
        let visible = self.palette_visible_commands();
        let current = self.palette_selected.get_untracked();
        let repaired = match current {
            Some(id) if visible.contains(&id) => Some(id),
            _ => visible.first().copied(),
        };
        if repaired != current {
            self.palette_selected.set(repaired);
        }
    }

    pub(crate) fn palette_visible_commands(&self) -> Vec<NoteCommandId> {
        let available = available_commands_untracked(self);
        matcher::filter_commands(&available, &self.palette_query.get_untracked())
    }

    pub(crate) fn palette_available_commands(&self) -> Vec<NoteCommandId> {
        available_commands_untracked(self)
    }

    pub(crate) fn palette_after_save_generation(&self) -> Option<u64> {
        self.palette_after_save_generation
            .with(|generation| *generation)
    }

    /// Complete the deferred focus handoff for a Save that opened the native
    /// dialog. The dialog owns focus while pending; once it settles, focus
    /// returns to the editor only if this palette lifecycle is still current.
    pub(crate) fn finish_palette_save_focus(&self, generation: u64) {
        if self.palette_after_save_generation.with(|pending| *pending) != Some(generation) {
            return;
        }
        self.palette_after_save_generation.replace(None);
        if self.palette_open.get_untracked()
            || self.palette_generation.get_untracked() != generation
        {
            return;
        }
        let note = *self;
        nsh_core::element::after_render(move || {
            if note.palette_open.get_untracked()
                || note.palette_generation.get_untracked() != generation
            {
                return;
            }
            note.focus_editor_or_page();
        });
    }

    fn restore_palette_focus(&self, generation: u64) {
        if self.palette_open.get_untracked()
            || self.palette_generation.get_untracked() != generation
        {
            return;
        }
        let source = self.palette_return_source.get();
        let restored = match source {
            PaletteFocusSource::Document => self.focus_ref_if_present(self.editor_ref),
            PaletteFocusSource::Home => self.focus_ref_if_present(self.home_new_md_ref),
            PaletteFocusSource::Templates => self.focus_ref_if_present(self.templates_route_ref),
        };
        if !restored {
            self.focus_surface_fallback();
        }
    }

    fn focus_ref_if_present(&self, target: ElementRef) -> bool {
        if target.node().is_some() {
            target.focus();
            true
        } else {
            false
        }
    }

    fn focus_surface_fallback(&self) {
        match self.view.get_untracked().active {
            ActiveView::Document(_) => {
                let _ = self.focus_ref_if_present(self.editor_ref);
            }
            ActiveView::Page(Page::Home) => {
                let _ = self.focus_ref_if_present(self.home_new_md_ref);
            }
            ActiveView::Page(Page::Templates) => {
                let _ = self.focus_ref_if_present(self.templates_route_ref);
            }
        }
    }

    fn focus_editor_or_page(&self) {
        if self.view.get_untracked().active_doc.is_some()
            && self.focus_ref_if_present(self.editor_ref)
        {
            return;
        }
        self.focus_surface_fallback();
    }
}
