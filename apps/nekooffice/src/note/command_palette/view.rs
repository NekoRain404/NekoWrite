//! Modal command palette: input, status, stable rows and focus containment.

use nekooffice_localization::{Message, MessageId};
use nsh_base::{button, dialog};
use nsh_core::element::input;
use nsh_core::prelude::*;

use super::copy::MAX_QUERY_SCALARS;
use crate::note::NoteCommandId;
use crate::note::NoteUi;
use crate::selector::text_for;
use crate::startup_migration::{BORDER, MUTED, PANEL, SELECTED, TEXT};

fn touch_palette_state(note: &NoteUi) {
    let _ = note.view.get();
    let _ = note.save_phase.get();
    let _ = note.open_pending.get();
    let _ = note.save_copy_phase.get();
    let _ = note.panel_open.get();
    let _ = note.rename_open.get();
    let _ = note.rename_composing.get();
    let _ = note.file_lease_epoch.get();
}

fn visible_for_view(note: &NoteUi) -> Vec<NoteCommandId> {
    let _ = note.palette_query.get();
    touch_palette_state(note);
    note.palette_visible_commands()
}

fn available_for_view(note: &NoteUi) -> Vec<NoteCommandId> {
    touch_palette_state(note);
    note.palette_available_commands()
}

pub(crate) fn command_palette(note: NoteUi) -> impl IntoElement {
    // Availability is derived from these signals, so the row list and
    // selection repair update when a worker changes a command's admission.
    let _ = note.palette_open.get();
    let _ = note.palette_query.get();
    let _ = note.palette_composing.get();
    let _ = note.palette_selected.get();
    let _ = note.palette_notice.get();
    let _ = note.palette_generation.get();
    let _ = note.view.get();
    let _ = note.save_phase.get();
    let _ = note.open_pending.get();
    let _ = note.save_copy_phase.get();
    let _ = note.panel_open.get();
    let _ = note.rename_open.get();
    let _ = note.rename_composing.get();
    let _ = note.file_lease_epoch.get();
    let backdrop = note;
    let cancel = note;
    dialog()
        .test_id("command-palette")
        .label(move || {
            SharedString::from(text_for(
                &note.locale_snapshot.get(),
                Message::new(MessageId::NotePaletteLabel),
            ))
        })
        .animation(ModalAnimation::None)
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .on_cancel(move || cancel.cancel_palette())
        .on_press(move || {})
        .focusable(false)
        .child(
            overlay()
                .inset_0()
                .test_id("command-palette-backdrop")
                .focusable(false)
                .on_press(move || backdrop.cancel_palette()),
        )
        .child(
            overlay()
                .inset_0()
                .pointer_events(PointerEvents::BoxNone)
                .flex_col()
                .items_center()
                .pt(px(142.0))
                .px(px(24.0))
                .child(panel(note)),
        )
}

fn panel(note: NoteUi) -> impl IntoElement {
    view()
        .w_full()
        .max_w(px(640.0))
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .focusable(false)
        .on_press(move || {})
        .child(input_row(note))
        .child(notice_line(note))
        .child(empty_line(note))
        .child(results_view(note))
}

fn input_row(note: NoteUi) -> impl IntoElement {
    let query_note = note;
    let composition_note = note;
    let submit_note = note;
    let close_note = note;
    let descendant_note = note;
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            input()
                .test_id("command-palette-input")
                .element_ref(&note.palette_input_ref)
                .label(move || {
                    SharedString::from(text_for(
                        &note.locale_snapshot.get(),
                        Message::new(MessageId::NotePaletteInputLabel),
                    ))
                })
                .placeholder(move || {
                    text_for(
                        &note.locale_snapshot.get(),
                        Message::new(MessageId::NotePalettePlaceholder),
                    )
                })
                .value(move || note.palette_query.get())
                .auto_focus(move || note.palette_open.get())
                .max_length(MAX_QUERY_SCALARS as u32)
                .submit_behavior(SubmitBehavior::Submit)
                .accessibility_active_descendant(move || {
                    let selected = descendant_note.palette_selected.get()?;
                    let visible = visible_for_view(&descendant_note);
                    let index = visible.iter().position(|id| *id == selected)?;
                    descendant_note.palette_row_refs.get(index).copied()
                })
                .flex_1()
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(BORDER)
                .on_change(move |text: &str| query_note.palette_query_changed(text))
                .on_composition_change(move |event: &Composition| {
                    composition_note.palette_composition_changed(event.composing);
                })
                .on_submit(move |_: &str| submit_note.activate_palette_submit()),
        )
        .child(
            button()
                .test_id("command-palette-close")
                .accessibility_label(move || {
                    Some(SharedString::from(text_for(
                        &note.locale_snapshot.get(),
                        Message::new(MessageId::Close),
                    )))
                })
                .disabled(move || note.palette_composing.get())
                .on_press(move || close_note.cancel_palette())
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

fn notice_line(note: NoteUi) -> impl IntoElement {
    dynamic(move || -> Option<AnyElement> {
        note.palette_notice.get().map(|notice| {
            text(move || text_for(&note.locale_snapshot.get(), notice.message()))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("command-palette-notice")
                .into_element()
        })
    })
}

fn empty_line(note: NoteUi) -> impl IntoElement {
    dynamic(move || -> Option<AnyElement> {
        if !visible_for_view(&note).is_empty() {
            return None;
        }
        let copy = if available_for_view(&note).is_empty() {
            MessageId::NotePaletteNoCommands
        } else {
            MessageId::NotePaletteNoMatches
        };
        Some(
            text(move || text_for(&note.locale_snapshot.get(), Message::new(copy)))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("command-palette-empty")
                .into_element(),
        )
    })
}

fn results_view(note: NoteUi) -> impl IntoElement {
    dynamic(move || -> Option<AnyElement> {
        let rows = visible_for_view(&note);
        if rows.is_empty() {
            return None;
        }
        Some(
            scroll()
                .test_id("command-palette-results")
                .w_full()
                .max_h(px(280.0))
                .child(
                    view().flex_col().gap(px(4.0)).children(
                        rows.into_iter()
                            .enumerate()
                            .map(|(index, id)| item_row(note, index, id)),
                    ),
                )
                .into_element(),
        )
    })
}

fn item_row(note: NoteUi, index: usize, id: NoteCommandId) -> impl IntoElement {
    let generation = note.palette_generation.get();
    let row_ref = note.palette_row_refs[index];
    let row_id = format!("command-palette-item-{}", id.id());
    button()
        .test_id(&row_id)
        .element_ref(&row_ref)
        .focusable(false)
        .accessibility_label(move || {
            Some(SharedString::from(text_for(
                &note.locale_snapshot.get(),
                Message::new(id.label_id()),
            )))
        })
        .accessibility_state(move || AccessibilityState {
            selected: note.palette_selected.get() == Some(id),
            ..AccessibilityState::default()
        })
        .bg(move || {
            if note.palette_selected.get() == Some(id) {
                SELECTED
            } else {
                PANEL
            }
        })
        .on_press(move || note.activate_palette_item(id, generation))
        .w_full()
        .flex_col()
        .gap(px(2.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(BORDER)
        .child(
            text(move || text_for(&note.locale_snapshot.get(), Message::new(id.label_id())))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT),
        )
}
