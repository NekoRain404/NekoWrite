//! Ctrl+N new Markdown shortcut: the only keyboard entry for a new memory tab.
//!
//! Guards run before any cleanup or session mutation so blocked presses only
//! consume the key. Success cleanup is shared with the existing Home actions.

use nekooffice_docs::{ActiveView, Page};

use super::{IME_PENDING, NEW_FAILED, NoteError, NoteKind, NoteUi};

impl NoteUi {
    pub(crate) fn new_note_shortcut(&self) {
        if self.prompt_live_untracked() {
            return;
        }
        if self.trash_reservation_active() || self.trash_panel_busy_untracked() {
            self.set_trash_busy_status();
            return;
        }
        if self.save_pending_untracked() {
            return;
        }
        if self.open_pending.get_untracked() {
            return;
        }
        if self.save_copy_pending_untracked() {
            return;
        }
        let view = self.view.get_untracked();
        if self.panel_open.get_untracked() && view.active == ActiveView::Page(Page::Home) {
            return;
        }
        if view
            .active_doc
            .as_ref()
            .is_some_and(|doc| doc.input_pending)
        {
            self.status.set(Some(IME_PENDING.to_owned()));
            return;
        }
        match self.session.with(|session| session.new_note(NoteKind::Md)) {
            Ok(_) => {
                self.clear_save_result();
                self.invalidate_open();
                self.invalidate_save_copy();
                self.clear_feedback();
                self.new_failed.set(false);
                self.status.set(None);
                self.sync();
            }
            Err(NoteError::InputPending(_)) => {
                self.status.set(Some(IME_PENDING.to_owned()));
            }
            Err(NoteError::SequenceExhausted) => {
                self.status.set(Some(NEW_FAILED.to_owned()));
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::save_copy::SaveCopyPhase;
    use crate::note::{NoteFilePorts, NoteSeed, NoteUi, SavePhase};
    use crate::route::{HOME_ROUTE_ID, TEMPLATES_ROUTE_ID};
    use crate::startup_migration::{
        unavailable_existing_file_port as existing, unavailable_selected_file_port as selected,
        unavailable_selected_file_read_port as read,
    };
    use nsh_core::element::Root;
    use nsh_core::prelude::*;
    use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
    use nsh_testing::Headless;

    fn make_note(panel: Signal<bool>) -> NoteUi {
        NoteUi::new(
            NoteSeed::default(),
            false,
            0,
            panel,
            NoteFilePorts::new(selected(), existing(), read()),
            signal(None),
            signal(HOME_ROUTE_ID),
        )
    }

    #[component]
    fn PrivateShortcutProbe() -> impl IntoElement {
        let dialog = make_note(signal(false));
        dialog.save_phase.set(SavePhase::DialogPending);
        dialog.save_ticket.set(Some(11));
        dialog.new_note_shortcut();
        let dialog_ok = dialog
            .session
            .with(|session| session.view().tabs.is_empty())
            && dialog.save_phase.get_untracked() == SavePhase::DialogPending
            && dialog.save_ticket.get_untracked() == Some(11);

        let copy = make_note(signal(false));
        copy.save_copy_phase.set(SaveCopyPhase::DialogPending);
        copy.save_copy_ticket.set(Some(22));
        copy.new_note_shortcut();
        let copy_ok = copy.session.with(|session| session.view().tabs.is_empty())
            && copy.save_copy_phase.get_untracked() == SaveCopyPhase::DialogPending
            && copy.save_copy_ticket.get_untracked() == Some(22);

        let templates = make_note(signal(true));
        templates
            .session
            .with(|session| session.show_page(nekooffice_docs::Page::Templates))
            .expect("templates");
        templates.sync();
        let on_templates = templates.current_route.get_untracked() == TEMPLATES_ROUTE_ID;
        templates.new_failed.set(true);
        templates.status.set(Some("old".to_owned()));
        templates.new_note_shortcut();
        let view = templates.view.get_untracked();
        let templates_ok = matches!(view.active, ActiveView::Document(_))
            && view.tabs.len() == 1
            && view.tabs[0].title == "Untitled MD"
            && on_templates
            && templates.current_route.get_untracked() == HOME_ROUTE_ID
            && templates.panel_open.get_untracked()
            && !templates.new_failed.get_untracked()
            && templates.status.get_untracked().is_none();

        let summary = format!("{dialog_ok}|{copy_ok}|{templates_ok}");
        nsh_core::element::desktop::window()
            .id("ctrl-n-private-probe")
            .title("Ctrl+N private probe")
            .content(move || text(summary.clone()).test_id("ctrl-n-private-state"))
    }

    // Helper-level only, not app_root: pinned nsh-testing 0.10.1 auto-answers
    // FileRequest::SaveDialog in the same step, and command-templates clears
    // panel_open, so public Headless cannot hold SavePhase::DialogPending or
    // active Page::Templates with panel_open. app_root covers the reachable
    // worker/open/panel-document paths in tests/note_session/new_shortcut.
    #[test]
    fn helper_only_dialog_pending_copy_dialog_and_hidden_templates_probe() -> Result<(), String> {
        let config = EngineConfig {
            viewport: Size::new(Points(960.0), Points(640.0)),
            environment: Environment {
                os: Os::Linux,
                idiom: Idiom::Desktop,
                color_scheme: ColorScheme::Light,
                ..Environment::default()
            },
            ..EngineConfig::new(Root::of::<PrivateShortcutProbe>())
        };
        let mut app = Headless::start(config).map_err(|error| error.to_string())?;
        app.wait_for("id:ctrl-n-private-state")?;
        let node = app
            .screen()
            .accessibility(Some("id:ctrl-n-private-state"))?
            .expect("probe node");
        assert_eq!(node.name, "true|true|true");
        Ok(())
    }
}
