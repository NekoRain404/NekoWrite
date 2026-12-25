//! Modal search overlay: input, status line, result rows and focus targets.

use nekooffice_localization::{Message, MessageId};
use nsh_base::{button, dialog};
use nsh_core::element::input;
use nsh_core::prelude::*;

use super::matcher::{MAX_SEARCH_QUERY_SCALARS, SearchHit};
use super::state::{
    clear_visible, count_message, empty_message, no_results, position_message, query_active,
    result_accessible_message,
};
use crate::note::NoteUi;
use crate::selector::text_for;
use crate::startup_migration::{BORDER, MUTED, PANEL, SELECTED, TEXT};

pub(crate) fn search_overlay(note: NoteUi) -> impl IntoElement {
    dialog()
        .test_id("note-search-overlay")
        .label(move || {
            SharedString::from(text_for(
                &note.locale_snapshot.get(),
                Message::new(MessageId::NoteSearchLabel),
            ))
        })
        .animation(ModalAnimation::None)
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .on_cancel(move || note.cancel_search())
        // The dialog root also absorbs presses so a modal press on the root
        // selector covers the backdrop without adding a backdrop test id.
        // It stays out of the Tab order so focus cycles only the controls.
        .on_press(move || {})
        .focusable(false)
        .child(
            overlay()
                .inset_0()
                .focusable(false)
                .accessibility_elements_hidden(true)
                .on_press(move || {}),
        )
        .child(
            overlay()
                .inset_0()
                .pointer_events(PointerEvents::BoxNone)
                .flex_col()
                .items_center()
                .pt(px(168.0))
                .px(px(24.0))
                .child(search_panel(note)),
        )
}

fn search_panel(note: NoteUi) -> impl IntoElement {
    view()
        .w_full()
        .max_w(px(720.0))
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(input_row(note))
        .child(status_line(note))
        .child(results_view(note))
}

fn input_row(note: NoteUi) -> impl IntoElement {
    let query_note = note;
    let composition_note = note;
    let submit_note = note;
    let clear_note = note;
    let close_note = note;
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            input()
                .test_id("note-search-input")
                .element_ref(&note.search_input_ref)
                .label(move || {
                    SharedString::from(text_for(
                        &note.locale_snapshot.get(),
                        Message::new(MessageId::NoteSearchLabel),
                    ))
                })
                .placeholder(move || {
                    text_for(
                        &note.locale_snapshot.get(),
                        Message::new(MessageId::NoteSearchPlaceholder),
                    )
                })
                .value(move || note.search_query.get())
                .auto_focus(move || note.search_open.get())
                .max_length(MAX_SEARCH_QUERY_SCALARS as u32)
                .submit_behavior(SubmitBehavior::Submit)
                .accessibility_active_descendant(move || {
                    note.search_selected
                        .get()
                        .and_then(|index| note.search_row_refs.get(index).copied())
                })
                .flex_1()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(BORDER)
                .on_change(move |text: &str| query_note.search_query_changed(text))
                .on_composition_change(move |event: &Composition| {
                    composition_note.search_composition_changed(event.composing);
                })
                .on_submit(move |_: &str| submit_note.activate_selected_search_result()),
        )
        .child(when(
            move || clear_visible(&note.search_query.get()),
            move || {
                button()
                    .test_id("note-search-clear")
                    .accessibility_label(move || {
                        Some(SharedString::from(text_for(
                            &note.locale_snapshot.get(),
                            Message::new(MessageId::NoteSearchClear),
                        )))
                    })
                    .disabled(move || note.search_composing.get())
                    .on_press(move || clear_note.clear_search_query())
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(BORDER)
                    .bg(PANEL)
                    .child(
                        text(move || {
                            text_for(
                                &note.locale_snapshot.get(),
                                Message::new(MessageId::NoteSearchClear),
                            )
                        })
                        .text_size(px(12.0))
                        .text_color(TEXT),
                    )
            },
        ))
        .child(
            button()
                .test_id("note-search-close")
                .accessibility_label(move || {
                    Some(SharedString::from(text_for(
                        &note.locale_snapshot.get(),
                        Message::new(MessageId::Close),
                    )))
                })
                .disabled(move || note.search_composing.get())
                .on_press(move || close_note.cancel_search())
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(BORDER)
                .bg(PANEL)
                .child(
                    text(move || {
                        text_for(&note.locale_snapshot.get(), Message::new(MessageId::Close))
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT),
                ),
        )
}

fn status_line(note: NoteUi) -> impl IntoElement {
    let count_note = note;
    let empty_note = note;
    let no_results_note = note;
    view()
        .flex_col()
        .gap(px(2.0))
        .child(when(
            move || {
                let results = count_note.search_results.get();
                let active = query_active(&count_note.search_query.get());
                count_message(results.tabs_open, active, results.total).is_some()
            },
            move || {
                text(move || {
                    let results = count_note.search_results.get();
                    let active = query_active(&count_note.search_query.get());
                    count_message(results.tabs_open, active, results.total)
                        .map(|message| text_for(&count_note.locale_snapshot.get(), message))
                        .unwrap_or_default()
                })
                .whitespace_normal()
                .text_size(px(11.0))
                .text_color(MUTED)
                .test_id("note-search-count")
            },
        ))
        .child(when(
            move || {
                let results = empty_note.search_results.get();
                let active = query_active(&empty_note.search_query.get());
                empty_message(results.tabs_open, active).is_some()
            },
            move || {
                text(move || {
                    let results = empty_note.search_results.get();
                    let active = query_active(&empty_note.search_query.get());
                    empty_message(results.tabs_open, active)
                        .map(|message| text_for(&empty_note.locale_snapshot.get(), message))
                        .unwrap_or_default()
                })
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("note-search-empty")
            },
        ))
        .child(when(
            move || {
                let results = no_results_note.search_results.get();
                let active = query_active(&no_results_note.search_query.get());
                no_results(results.tabs_open, active, results.total)
            },
            move || {
                text(move || {
                    text_for(
                        &no_results_note.locale_snapshot.get(),
                        Message::new(MessageId::NoteSearchNoResults),
                    )
                })
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("note-search-no-results")
            },
        ))
}

fn results_view(note: NoteUi) -> impl IntoElement {
    dynamic(move || -> Option<AnyElement> {
        let hits = note.search_results.get().hits;
        if hits.is_empty() {
            return None;
        }
        Some(
            scroll()
                .test_id("note-search-results")
                .w_full()
                .max_h(px(260.0))
                .child(
                    view().flex_col().gap(px(4.0)).children(
                        hits.into_iter()
                            .enumerate()
                            .map(|(index, hit)| result_row(note, index, hit)),
                    ),
                )
                .into_element(),
        )
    })
}

fn result_row(note: NoteUi, index: usize, hit: SearchHit) -> impl IntoElement {
    let number = index + 1;
    let row_id = format!("note-search-result-{number}");
    let heading_id = format!("note-search-result-title-{number}");
    let position_id = format!("note-search-result-position-{number}");
    let snippet_id = format!("note-search-result-snippet-{number}");
    let heading = hit.heading();
    let position = hit.position;
    let accessible_hit = hit.clone();
    let snippet = hit.snippet;
    let row_ref = note.search_row_refs[index];
    let row_note = note;
    button()
        .test_id(&row_id)
        .element_ref(&row_ref)
        .focusable(false)
        .accessibility_label(move || {
            let snapshot = note.locale_snapshot.get();
            let position_text = text_for(&snapshot, position_message(position));
            Some(SharedString::from(text_for(
                &snapshot,
                result_accessible_message(&accessible_hit, &position_text),
            )))
        })
        .accessibility_state(move || AccessibilityState {
            selected: note.search_selected.get() == Some(index),
            ..AccessibilityState::default()
        })
        .bg(move || {
            if note.search_selected.get() == Some(index) {
                SELECTED
            } else {
                PANEL
            }
        })
        .on_press(move || row_note.activate_search_result(index))
        .w_full()
        .flex_col()
        .gap(px(2.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(BORDER)
        .child(
            text(heading)
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id(&heading_id),
        )
        .child(
            text(move || text_for(&note.locale_snapshot.get(), position_message(position)))
                .whitespace_normal()
                .text_size(px(11.0))
                .text_color(MUTED)
                .test_id(&position_id),
        )
        .child(
            text(snippet)
                .whitespace_normal()
                .text_size(px(11.0))
                .text_color(TEXT)
                .test_id(&snippet_id),
        )
}
