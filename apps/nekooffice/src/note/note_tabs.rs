//! Tab strip for in-memory note tabs: stable display numbers and fixed
//! dirty ` •` then preedit `…` suffix order.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use super::note_close_prompt;
use crate::app::{BootstrapPage, resolved_page};
use crate::note::{BORDER, IME_PENDING, MUTED, NoteError, NoteKind, NoteUi, PANEL, TEXT, TabView};
use crate::route::{HOME_ROUTE_ID, RouteRegistry, TEMPLATES_ROUTE_ID};
use crate::selector::text_for;
use crate::startup_migration::page_panel;
use nekooffice_docs::{ActiveView, Page};

fn tab_label(view: &TabView) -> String {
    let mut label = format!("#{} {}", view.display, view.title);
    if view.dirty {
        label.push_str(" •");
    }
    if view.reconciling {
        label.push_str(" ?");
    }
    if view.input_pending {
        label.push('…');
    }
    label
}

pub(crate) fn tab_strip(note: NoteUi) -> impl IntoElement {
    view()
        .test_id("note-tabs")
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .min_h(px(20.0))
        .child(each(
            move || note.view.get().tabs,
            |tab: &TabView| tab.open,
            move |tab, _| tab_chip(tab, note),
        ))
        .child(when(
            move || note.view.get().tabs.is_empty(),
            move || text("").test_id("note-tabs-empty"),
        ))
}

fn tab_chip(tab: ReadSignal<TabView>, note: NoteUi) -> impl IntoElement {
    let open = tab.get_untracked().open;
    let display = tab.get_untracked().display;
    let tab_ref = note.tab_element_ref(open);
    let tab_id = format!("note-tab-{display}");
    let close_id = format!("note-tab-close-{display}");
    let close_tab = tab;
    let close_snapshot = note.locale_snapshot;
    view()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .child(
            button()
                .test_id(&tab_id)
                .element_ref(&tab_ref)
                .disabled(move || {
                    note.prompt_live() || note.save_pending() || note.trash_reservation_active()
                })
                .on_press(move || note.activate_tab(open))
                .px(px(7.0))
                .py(px(4.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(BORDER)
                .bg(move || {
                    if note.view.get().active == ActiveView::Document(open) {
                        crate::startup_migration::SELECTED
                    } else {
                        PANEL
                    }
                })
                .child(
                    text(move || tab_label(&tab.get()))
                        .text_size(px(12.0))
                        .text_color(TEXT),
                ),
        )
        .child(
            button()
                .test_id(&close_id)
                .disabled(move || note.prompt_live() || note.trash_reservation_active())
                .accessibility_label(move || {
                    let tab = close_tab.get();
                    let display = tab.display.to_string();
                    let message = Message::with_texts(
                        MessageId::NoteTabCloseLabel,
                        &[("display", display.as_str()), ("title", tab.title.as_str())],
                    );
                    Some(SharedString::from(text_for(&close_snapshot.get(), message)))
                })
                .on_press(move || {
                    note_close(note, open);
                })
                .px(px(5.0))
                .py(px(4.0))
                .rounded(px(7.0))
                .child(text("×").text_size(px(12.0)).text_color(MUTED)),
        )
}

fn note_close(note: NoteUi, open: nekooffice_docs::OpenId) {
    if note.history_close_blocked() {
        return;
    }
    if note.save_close_blocked() {
        return;
    }
    if note.history_open.get_untracked() && note.history_source_matches(open) {
        note.close_save_history();
    }
    if note.prompt_live_untracked() {
        return;
    }
    note.invalidate_open();
    note.invalidate_save_copy();
    let active_before = note.session.with(|session| session.active());
    let result = note.session.with(|session| session.begin_close_tab(open));
    match result {
        Ok(progress) => {
            note_close_prompt::handle_progress(note, progress, false, None, active_before)
        }
        Err(NoteError::PromptActive) => {}
        Err(NoteError::InputPending(_)) => {
            note.status.set(Some(IME_PENDING.to_owned()));
        }
        Err(_) => {}
    }
}

impl NoteUi {
    pub(crate) fn retain_tab_refs(&self, open_tabs: &[nekooffice_docs::OpenId]) {
        self.tab_refs
            .with(|refs| refs.retain(|open, _| open_tabs.contains(open)));
    }

    pub(crate) fn tab_element_ref(&self, open: nekooffice_docs::OpenId) -> ElementRef {
        if let Some(existing) = self.tab_refs.with(|refs| refs.get(&open).copied()) {
            return existing;
        }
        let target = element_ref();
        self.tab_refs.with(|refs| {
            refs.insert(open, target);
        });
        target
    }

    /// Focus destination after a palette close command renders: the active
    /// tab chip, or the current page's primary landing control.
    pub(crate) fn focus_active_tab_or_page(&self) -> bool {
        let view = self.view.get_untracked();
        if let Some(doc) = view.active_doc.as_ref() {
            if let Some(target) = self.tab_refs.with(|refs| refs.get(&doc.open).copied())
                && target.node().is_some()
            {
                target.focus();
                return true;
            }
            if self.editor_ref.node().is_some() {
                self.editor_ref.focus();
                return true;
            }
            return false;
        }
        let target = match view.active {
            ActiveView::Page(Page::Home) => Some(self.home_new_md_ref),
            ActiveView::Page(Page::Templates) => Some(self.templates_route_ref),
            ActiveView::Document(_) => None,
        };
        if let Some(target) = target
            && target.node().is_some()
        {
            target.focus();
            return true;
        }
        false
    }

    /// Window-level Ctrl+W entry: only the active document tab is closable.
    /// Prompt-live is checked before `note_close` so a live prompt is never
    /// touched by the pending save/dialog gates inside that shared path.
    pub(crate) fn close_active_tab(&self) {
        let Some(open) = self.session.with(|session| match session.active() {
            ActiveView::Document(open) => Some(open),
            _ => None,
        }) else {
            return;
        };
        if self.prompt_live_untracked() {
            return;
        }
        note_close(*self, open);
    }

    /// Shared success closure for an active tab change (never clears the
    /// Save result; callers keep their own preconditions and ordering).
    pub(crate) fn finish_active_tab_change(&self) {
        self.invalidate_open();
        self.invalidate_save_copy();
        self.clear_feedback();
        self.status.set(None);
        self.sync();
    }

    pub(crate) fn clear_feedback(&self) {
        self.edit_error.set(false);
        self.close_blocked.set(None);
        self.close_stale.set(false);
    }

    pub(crate) fn new_note(&self, kind: NoteKind) {
        if self.trash_reservation_active() || self.trash_panel_busy_untracked() {
            self.set_trash_busy_status();
            return;
        }
        if self.prompt_live_untracked()
            || self.history_restore_pending.get_untracked()
            || self.open_pending.get_untracked()
            || self.save_copy_pending_untracked()
            || self.save_pending_untracked()
        {
            return;
        }
        self.clear_save_result();
        self.invalidate_open();
        self.invalidate_save_copy();
        match self.session.with(|session| session.new_note(kind)) {
            Ok(_) => {
                self.new_failed.set(false);
                self.clear_feedback();
                self.status.set(None);
                self.sync();
            }
            Err(NoteError::PromptActive) => {}
            Err(NoteError::InputPending(_)) => {
                self.status.set(Some(IME_PENDING.to_owned()));
            }
            Err(_) => {
                self.new_failed.set(true);
            }
        }
    }

    pub(crate) fn navigate_page(&self, page: Page) {
        if self.trash_reservation_active() || self.trash_panel_busy_untracked() {
            self.set_trash_busy_status();
            return;
        }

        if self.save_pending_untracked() || self.history_restore_pending.get_untracked() {
            return;
        }
        if self.history_open.get_untracked() {
            self.close_save_history();
        }
        self.clear_save_result();
        match self.session.with(|session| session.show_page(page)) {
            Ok(()) => {
                self.invalidate_open();
                self.invalidate_save_copy();
                self.clear_feedback();
                self.status.set(None);
                self.sync();
            }
            Err(NoteError::PromptActive) => {}
            Err(NoteError::InputPending(_)) => {
                self.status.set(Some(IME_PENDING.to_owned()));
            }
            Err(_) => {}
        }
    }

    pub(crate) fn activate_tab(&self, open: nekooffice_docs::OpenId) {
        if self.trash_reservation_active() || self.trash_panel_busy_untracked() {
            self.set_trash_busy_status();
            return;
        }
        if self.save_pending_untracked() {
            return;
        }
        self.clear_save_result();
        let before = self.session.with(|session| session.active());
        match self.session.with(|session| session.activate(open)) {
            Ok(()) => {
                let after = self.session.with(|session| session.active());
                if after != before {
                    self.finish_active_tab_change();
                } else {
                    self.clear_feedback();
                    self.status.set(None);
                    self.sync();
                }
            }
            Err(NoteError::PromptActive) => {}
            Err(NoteError::InputPending(_)) => {
                self.status.set(Some(IME_PENDING.to_owned()));
            }
            Err(_) => {}
        }
    }
}

pub(crate) fn content_area(
    note: NoteUi,
    panel_open: Signal<bool>,
    routes: Stored<RouteRegistry>,
    location: impl Fn() -> AnyElement + 'static,
) -> impl IntoElement {
    view().flex_1().min_h(px(0.0)).flex_col().child(
        when(
            move || note.is_page(Page::Home) && panel_open.get() && !note.prompt_live(),
            location,
        )
        .otherwise(move || {
            when(
                move || note.has_active_document(),
                move || crate::note::document_panel(note),
            )
            .otherwise(move || {
                view().flex_1().min_h(px(0.0)).child(
                    scroll().flex_1().min_h(px(0.0)).child(
                        view()
                            .flex_col()
                            .gap(px(8.0))
                            .child(each(
                                move || {
                                    let route_id = match note.view.get().active {
                                        ActiveView::Page(Page::Templates) => TEMPLATES_ROUTE_ID,
                                        ActiveView::Page(Page::Home) | ActiveView::Document(_) => {
                                            HOME_ROUTE_ID
                                        }
                                    };
                                    vec![routes.with(|routes| resolved_page(routes, route_id))]
                                },
                                |page: &BootstrapPage| page.key.clone(),
                                |page, _| page_panel(page),
                            ))
                            .child(when(
                                move || note.is_page(Page::Home),
                                move || crate::note::home_section(note),
                            ))
                            .child(when(
                                move || note.is_page(Page::Templates),
                                crate::note::templates_notice,
                            )),
                    ),
                )
            })
        }),
    )
}
