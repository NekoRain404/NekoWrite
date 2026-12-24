//! Window-level Ctrl+Tab / Ctrl+Shift+Tab guards and active-switch closure.

use nekooffice_docs::{ActiveView, Page};

use super::{IME_PENDING, NoteError, NoteUi};

impl NoteUi {
    /// Cycle tabs with the frozen guard order: prompt, visible Home panel,
    /// save pending, empty tabs. Only a confirmed active change clears the
    /// save result and runs the shared activation closure.
    pub(crate) fn cycle_tabs(&self, delta: i32) {
        if self.trash_reservation_active() || self.trash_panel_busy_untracked() {
            self.set_trash_busy_status();
            return;
        }
        if self.prompt_live_untracked() {
            return;
        }
        let before = self.view.get_untracked().active;
        if self.panel_open.get_untracked() && before == ActiveView::Page(Page::Home) {
            return;
        }
        if self.save_pending_untracked() {
            return;
        }
        if self.view.get_untracked().tabs.is_empty() {
            return;
        }
        let before_active = self.session.with(|session| session.active());
        match self.session.with(|session| session.cycle_tabs(delta)) {
            Ok(None) => {}
            Ok(Some(target)) => {
                let after = self.session.with(|session| session.active());
                if after == before_active || before_active == ActiveView::Document(target) {
                    return;
                }
                self.clear_save_result();
                self.finish_active_tab_change();
            }
            Err(NoteError::InputPending(_)) => {
                self.status.set(Some(IME_PENDING.to_owned()));
            }
            Err(_) => {}
        }
    }
}
