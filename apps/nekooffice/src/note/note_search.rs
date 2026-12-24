//! Open-tab Markdown search: pure matcher, state helpers and modal view.

pub mod matcher;
mod state;
mod view;

pub use matcher::search_tabs;
pub use matcher::{
    MAX_SEARCH_QUERY_SCALARS, MAX_SEARCH_RESULTS, MAX_SNIPPET_SCALARS, SearchHit, SearchPosition,
    SearchResults, SearchTab,
};
use state::move_selection;
pub(crate) use view::search_overlay;

use nekooffice_docs::{ActiveView, Page};
use nsh_core::{RevealOptions, ScrollAlignment};

use super::NoteUi;

impl NoteUi {
    pub(crate) fn open_search(&self) {
        if self.search_open.get_untracked() {
            self.search_input_ref.focus();
            if !self.search_composing.get_untracked() {
                let end = self
                    .search_query
                    .with(|query| query.encode_utf16().count() as u32);
                self.search_input_ref.set_selection(0, end);
            }
            return;
        }
        if self.prompt_live_untracked() {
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
            self.status.set(Some(super::IME_PENDING.to_owned()));
            return;
        }
        if self.rename_open.get_untracked().is_some() || self.rename_composing.get_untracked() {
            return;
        }
        self.search_query.set(String::new());
        self.search_composing.set(false);
        self.search_selected.set(None);
        self.refresh_search_results();
        self.search_open.set(true);
    }

    pub(crate) fn search_query_changed(&self, text: &str) {
        if !self.search_open.get_untracked() {
            return;
        }
        self.search_query.set(text.to_owned());
        self.refresh_search_results();
    }

    pub(crate) fn search_composition_changed(&self, composing: bool) {
        self.search_composing.set(composing);
    }

    pub(crate) fn clear_search_query(&self) {
        if self.search_composing.get_untracked() || !self.search_open.get_untracked() {
            return;
        }
        self.search_query.set(String::new());
        self.refresh_search_results();
        self.search_input_ref.focus();
    }

    pub(crate) fn cancel_search(&self) {
        self.close_search(true);
    }

    pub(crate) fn close_search_for_window(&self) {
        self.close_search(false);
    }

    fn close_search(&self, restore_focus: bool) {
        if !self.search_open.get_untracked() {
            return;
        }
        if restore_focus && self.search_composing.get_untracked() {
            return;
        }
        self.search_open.set(false);
        self.search_query.set(String::new());
        self.search_composing.set(false);
        self.search_results.set(SearchResults::default());
        self.search_selected.set(None);
        if restore_focus {
            let note = *self;
            nsh_core::element::after_render(move || note.focus_after_search_close());
        }
    }

    fn focus_after_search_close(&self) {
        let view = self.view.get_untracked();
        if view.active_doc.is_some() {
            self.editor_ref.focus();
            return;
        }
        match view.active {
            ActiveView::Page(Page::Home) => self.home_new_md_ref.focus(),
            ActiveView::Page(Page::Templates) => self.templates_route_ref.focus(),
            ActiveView::Document(_) => {}
        }
    }

    pub(crate) fn move_search_selection(&self, delta: i32) {
        if !self.search_open.get_untracked() {
            return;
        }
        let results = self.search_results.get_untracked();
        let selected = move_selection(
            self.search_selected.get_untracked(),
            results.hits.len(),
            delta,
        );
        self.search_selected.set(selected);
        if let Some(index) = selected {
            self.reveal_search_row(index);
        }
        self.search_input_ref.focus();
    }

    pub(crate) fn activate_selected_search_result(&self) {
        if !self.search_open.get_untracked() {
            return;
        }
        if let Some(index) = self.search_selected.get_untracked() {
            self.activate_search_result(index);
        }
    }

    pub(crate) fn activate_search_result(&self, index: usize) {
        if !self.search_open.get_untracked() {
            return;
        }
        let Some(hit) = self.search_results.get_untracked().hits.get(index).cloned() else {
            self.close_search(true);
            return;
        };
        let exists = self
            .session
            .with(|session| session.view().tabs.iter().any(|tab| tab.open == hit.open));
        if !exists {
            self.close_search(true);
            return;
        }
        self.activate_tab(hit.open);
        self.search_input_ref.focus();
    }

    fn refresh_search_results(&self) {
        let tabs = self.session.with(|session| session.search_tabs());
        let query = self.search_query.get_untracked();
        let results = search_tabs(&tabs, &query);
        let selected = if results.hits.is_empty() {
            None
        } else {
            Some(0)
        };
        self.search_results.set(results);
        self.search_selected.set(selected);
        if selected.is_some() {
            let note = *self;
            nsh_core::element::after_render(move || note.reveal_search_selection());
        }
    }

    fn reveal_search_selection(&self) {
        if !self.search_open.get_untracked() {
            return;
        }
        if let Some(index) = self.search_selected.get_untracked() {
            self.reveal_search_row(index);
        }
    }

    fn reveal_search_row(&self, index: usize) {
        if let Some(row) = self.search_row_refs.get(index) {
            row.reveal(
                RevealOptions::default()
                    .vertical(ScrollAlignment::Nearest)
                    .animated(false),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::save_copy::SaveCopyPhase;
    use crate::note::{NoteFilePorts, NoteKind, NoteSeed, NoteUi, OpenId, SavePhase, bind_window};
    use crate::route::HOME_ROUTE_ID;
    use crate::startup_migration::{
        unavailable_existing_file_port as existing, unavailable_selected_file_port as selected,
        unavailable_selected_file_read_port as read,
    };
    use nsh_core::KeyEvent;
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

    fn open_note(note: &NoteUi, body: &str) -> OpenId {
        let open = note
            .session
            .with(|session| session.new_note(NoteKind::Md))
            .expect("note");
        let generation = note
            .session
            .with(|session| session.mount_editor(open))
            .expect("mount");
        note.session
            .with(|session| session.edit_from_editor(open, generation, None, body))
            .expect("edit");
        note.sync();
        open
    }

    #[component]
    fn PrivateSearchStateProbe() -> impl IntoElement {
        let dialog = make_note(signal(false));
        dialog.save_phase.set(SavePhase::DialogPending);
        dialog.save_ticket.set(Some(11));
        dialog.status.set(Some("old".to_owned()));
        dialog.open_search();
        let dialog_ok = !dialog.search_open.get_untracked()
            && dialog.search_query.get_untracked().is_empty()
            && dialog.save_phase.get_untracked() == SavePhase::DialogPending
            && dialog.save_ticket.get_untracked() == Some(11)
            && dialog.status.get_untracked().as_deref() == Some("old");

        let copy = make_note(signal(false));
        copy.save_copy_phase.set(SaveCopyPhase::DialogPending);
        copy.save_copy_ticket.set(Some(22));
        copy.status.set(Some("old2".to_owned()));
        copy.open_search();
        let copy_ok = !copy.search_open.get_untracked()
            && copy.search_query.get_untracked().is_empty()
            && copy.save_copy_phase.get_untracked() == SaveCopyPhase::DialogPending
            && copy.save_copy_ticket.get_untracked() == Some(22)
            && copy.status.get_untracked().as_deref() == Some("old2");

        let home = make_note(signal(true));
        home.status.set(Some("old3".to_owned()));
        home.open_search();
        let home_ok = !home.search_open.get_untracked()
            && home.panel_open.get_untracked()
            && home.status.get_untracked().as_deref() == Some("old3");

        let templates = make_note(signal(true));
        templates
            .session
            .with(|session| session.show_page(nekooffice_docs::Page::Templates))
            .expect("templates");
        templates.sync();
        templates.open_search();
        let templates_ok = templates.search_open.get_untracked()
            && templates.panel_open.get_untracked()
            && templates.search_query.get_untracked().is_empty()
            && !templates.search_results.get_untracked().tabs_open;

        let summary = format!("{dialog_ok}|{copy_ok}|{home_ok}|{templates_ok}");
        nsh_core::element::desktop::window()
            .id("search-private-probe")
            .title("Search private probe")
            .content(move || text(summary.clone()).test_id("search-private-state"))
    }

    // Helper-level only, not app_root: pinned nsh-testing 0.10.1 answers
    // FileRequest::SaveDialog in the same step, and command-templates clears
    // panel_open, so public Headless cannot hold SavePhase::DialogPending,
    // SaveCopyPhase::DialogPending, or active Page::Templates with
    // panel_open. The app_root guards are covered in tests/note_session/search.
    #[test]
    fn helper_only_dialog_pending_copy_dialog_home_and_hidden_templates_probe() -> Result<(), String>
    {
        let config = EngineConfig {
            viewport: Size::new(Points(960.0), Points(640.0)),
            environment: Environment {
                os: Os::Linux,
                idiom: Idiom::Desktop,
                color_scheme: ColorScheme::Light,
                ..Environment::default()
            },
            ..EngineConfig::new(Root::of::<PrivateSearchStateProbe>())
        };
        let mut app = Headless::start(config).map_err(|error| error.to_string())?;
        app.wait_for("id:search-private-state")?;
        let node = app
            .screen()
            .accessibility(Some("id:search-private-state"))?
            .expect("probe node");
        assert_eq!(node.name, "true|true|true|true");
        Ok(())
    }

    // Helper-only, not app_root: this custom window binds NoteUi's real window
    // key handlers beside a focused pad so Headless can observe Up/Down
    // delivery; editor text has no arrow-key cursor defaults to observe it.
    fn key_probe_window() -> impl IntoElement {
        let note = make_note(signal(false));
        open_note(&note, "needle one\nneedle two");
        let pad_ref = element_ref();
        let heard = signal(String::from("none"));
        nsh_core::element::desktop::window()
            .id("search-key-probe")
            .title("Search key probe")
            .content(move || {
                let win = nsh_core::element::desktop::current_window();
                bind_window(note, &win);
                view()
                    .test_id("search-key-root")
                    .flex_col()
                    .child(
                        nsh_base::button()
                            .test_id("search-key-focus")
                            .on_press(move || pad_ref.focus())
                            .child(text("focus")),
                    )
                    .child(
                        view()
                            .test_id("search-key-pad")
                            .element_ref(&pad_ref)
                            .h(px(40.0))
                            .focusable(true)
                            .on_key_down(move |event: &KeyEvent| {
                                heard.set(event.key.as_ref().to_owned());
                            }),
                    )
                    .child(text(move || heard.get()).test_id("search-key-heard"))
                    .child(when(
                        move || note.search_open.get(),
                        move || search_overlay(note),
                    ))
            })
    }

    // Helper-only, not app_root: custom key probe component for bind_window's
    // Up/Down pass-through handle.
    #[component]
    fn PrivateKeyProbe() -> impl IntoElement {
        key_probe_window()
    }

    // Helper-only, not app_root: the focused-pad window above stands in for
    // the real app_root editor, which cannot expose closed pass-through.
    #[test]
    fn private_key_probe_up_down_pass_through_closed_and_are_consumed_open() -> Result<(), String> {
        let config = EngineConfig {
            viewport: Size::new(Points(960.0), Points(640.0)),
            environment: Environment {
                os: Os::Linux,
                idiom: Idiom::Desktop,
                color_scheme: ColorScheme::Light,
                ..Environment::default()
            },
            ..EngineConfig::new(Root::of::<PrivateKeyProbe>())
        };
        let mut app = Headless::start(config).map_err(|error| error.to_string())?;
        app.wait_for("id:search-key-focus")?;
        app.press("id:search-key-focus")?;
        app.press_key("up")?;
        app.wait_for("id:search-key-heard")?;
        let heard_up = app
            .screen()
            .accessibility(Some("id:search-key-heard"))?
            .expect("heard")
            .name;
        assert_ne!(heard_up, "none");
        app.press_key("down")?;
        let heard_down = app
            .screen()
            .accessibility(Some("id:search-key-heard"))?
            .expect("heard")
            .name;
        assert_ne!(heard_down, heard_up);

        app.press_key("mod+k")?;
        app.wait_for("id:note-search-overlay")?;
        app.type_text("id:note-search-input", "needle")?;
        assert_eq!(
            app.screen()
                .accessibility(Some("id:note-search-count"))?
                .expect("count")
                .name,
            "2 matches"
        );
        assert_eq!(
            app.screen().active_descendant("id:note-search-input")?,
            Some(app.screen().id("id:note-search-result-1")?)
        );
        app.press_key("down")?;
        assert_eq!(
            app.screen().active_descendant("id:note-search-input")?,
            Some(app.screen().id("id:note-search-result-2")?)
        );
        app.press_key("up")?;
        assert_eq!(
            app.screen().active_descendant("id:note-search-input")?,
            Some(app.screen().id("id:note-search-result-1")?)
        );
        assert_eq!(
            app.screen()
                .accessibility(Some("id:search-key-heard"))?
                .expect("heard")
                .name,
            heard_down,
            "open search consumes Up/Down"
        );
        app.press_key("escape")?;
        app.wait_for_gone("id:note-search-overlay", std::time::Duration::from_secs(2))?;
        app.press("id:search-key-focus")?;
        app.press_key("up")?;
        assert_eq!(
            app.screen()
                .accessibility(Some("id:search-key-heard"))?
                .expect("heard")
                .name,
            heard_up,
            "closed search passes Up/Down through"
        );
        Ok(())
    }

    // Helper-only, not app_root: removing a search target while the modal is
    // open is not reachable through public app_root shortcuts, so this probe
    // drives the session close from a test-only key to hit the stale result.
    fn missing_target_window() -> impl IntoElement {
        let note = make_note(signal(false));
        let open = note
            .session
            .with(|session| session.open_source(NoteKind::Md, "target.md", "needle target"))
            .expect("target tab");
        note.sync();
        nsh_core::element::desktop::window()
            .id("search-missing-probe")
            .title("Search missing target probe")
            .content(move || {
                let win = nsh_core::element::desktop::current_window();
                bind_window(note, &win);
                nsh_core::element::on_key_with(
                    "mod+shift+j",
                    KeyOptions {
                        when: nsh_core::keymap::When::Always,
                        ..Default::default()
                    },
                    move |_| {
                        let _ = note.session.with(|session| session.begin_close_tab(open));
                        note.sync();
                    },
                );
                let state = move || {
                    format!(
                        "{}|{}|{}|{}",
                        note.search_open.get(),
                        note.search_query.get(),
                        note.search_selected.get().is_some(),
                        note.search_results.get().total,
                    )
                };
                view()
                    .test_id("search-missing-root")
                    .child(text(state).test_id("search-missing-state"))
                    .child(when(
                        move || note.search_open.get(),
                        move || search_overlay(note),
                    ))
            })
    }

    // Helper-only, not app_root: custom stale-target probe component.
    #[component]
    fn PrivateMissingTargetProbe() -> impl IntoElement {
        missing_target_window()
    }

    // Helper-only, not app_root: stale-target branch probe above.
    #[test]
    fn helper_only_missing_target_closes_and_clears_without_activation() -> Result<(), String> {
        let config = EngineConfig {
            viewport: Size::new(Points(960.0), Points(640.0)),
            environment: Environment {
                os: Os::Linux,
                idiom: Idiom::Desktop,
                color_scheme: ColorScheme::Light,
                ..Environment::default()
            },
            ..EngineConfig::new(Root::of::<PrivateMissingTargetProbe>())
        };
        let mut app = Headless::start(config).map_err(|error| error.to_string())?;
        app.wait_for("id:search-missing-state")?;
        app.press_key("mod+k")?;
        app.wait_for("id:note-search-overlay")?;
        app.type_text("id:note-search-input", "needle")?;
        let text_of = |selector: &str, app: &Headless| {
            app.screen()
                .accessibility(Some(selector))
                .expect("selector")
                .map(|node| node.name)
                .unwrap_or_default()
        };
        assert_eq!(
            text_of("id:search-missing-state", &app),
            "true|needle|true|1"
        );
        app.press_key("mod+shift+j")?;
        assert_eq!(
            text_of("id:search-missing-state", &app),
            "true|needle|true|1"
        );
        app.press_key("enter")?;
        app.wait_for_gone("id:note-search-overlay", std::time::Duration::from_secs(2))?;
        assert_eq!(text_of("id:search-missing-state", &app), "false||false|0");
        Ok(())
    }
}
