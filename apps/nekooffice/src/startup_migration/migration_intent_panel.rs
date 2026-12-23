//! Rendering for the pending migration intent confirmation, running and
//! outcome surfaces. All actions delegate to `DiscoveryUi`; no IO lives here.

use nsh_core::prelude::*;

use super::discovery::DiscoveryUi;
use super::migration_intent_result::{
    CONFIRM_NOTE_TEXT, CONFIRM_TITLE_TEXT, IMPACT_TEXT, MARKER_LABEL_TEXT, MigrationIntentView,
    RUNNING_CANCEL_MESSAGE_TEXT, RUNNING_MESSAGE_TEXT, RUNNING_NOTE_TEXT, RUNNING_TITLE_TEXT,
    SOURCE_LABEL_TEXT, TARGET_LABEL_TEXT,
};
use super::{BORDER, MUTED, PANEL, TEXT, panel_button};
use crate::route::HOME_ROUTE_ID;

fn surface_text(test_id: &'static str, text_fn: impl Fn() -> String + 'static) -> impl IntoElement {
    text(text_fn)
        .text_size(px(13.0))
        .text_color(TEXT)
        .test_id(test_id)
}

fn path_block(
    label_id: &'static str,
    label: &'static str,
    value_id: &'static str,
    state: Signal<MigrationIntentView>,
    pick: impl Fn(&super::migration_intent_result::ConfirmView) -> String + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(2.0))
        .child(
            text(label)
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id(label_id),
        )
        .child(surface_text(value_id, move || match state.get() {
            MigrationIntentView::Confirm(confirm) => pick(&confirm),
            _ => String::new(),
        }))
}

fn confirm_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let state = ui.migration_intent_view();
    let record_ui = ui.clone();
    let cancel_ui = ui.clone();
    let close_ui = ui;
    view()
        .test_id("migration-intent-confirm-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .p(px(16.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(CONFIRM_TITLE_TEXT)
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("migration-intent-confirm-title"),
        )
        .child(
            text(CONFIRM_NOTE_TEXT)
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("migration-intent-confirm-note"),
        )
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(path_block(
                        "migration-intent-source-label",
                        SOURCE_LABEL_TEXT,
                        "migration-intent-source",
                        state,
                        |confirm| confirm.source_display.clone(),
                    ))
                    .child(path_block(
                        "migration-intent-target-label",
                        TARGET_LABEL_TEXT,
                        "migration-intent-target",
                        state,
                        |confirm| confirm.target_display.clone(),
                    ))
                    .child(path_block(
                        "migration-intent-marker-label",
                        MARKER_LABEL_TEXT,
                        "migration-intent-marker",
                        state,
                        |confirm| confirm.marker_display.clone(),
                    ))
                    .child(
                        text(IMPACT_TEXT)
                            .text_size(px(12.0))
                            .text_color(TEXT)
                            .test_id("migration-intent-impact"),
                    ),
            ),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(panel_button(
                    "migration-intent-confirm",
                    "Record intent",
                    move || {
                        record_ui.confirm_migration_intent();
                    },
                ))
                .child(panel_button(
                    "migration-intent-confirm-cancel",
                    "Cancel",
                    move || {
                        cancel_ui.cancel_migration_intent_confirmation();
                    },
                ))
                .child(panel_button("data-location-close", "Close", move || {
                    close_ui.invalidate();
                    panel_open.set(false);
                    current_route.set(HOME_ROUTE_ID);
                })),
        )
}

fn running_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let cancel_requested = ui.migration_intent_cancel_requested();
    let cancel_ui = ui.clone();
    let close_ui = ui;
    view()
        .test_id("migration-intent-running-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .p(px(16.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(RUNNING_TITLE_TEXT)
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("migration-intent-running-title"),
        )
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(surface_text(
                        "migration-intent-running-message",
                        move || {
                            if cancel_requested.get() {
                                RUNNING_CANCEL_MESSAGE_TEXT.to_owned()
                            } else {
                                RUNNING_MESSAGE_TEXT.to_owned()
                            }
                        },
                    ))
                    .child(
                        text(RUNNING_NOTE_TEXT)
                            .text_size(px(12.0))
                            .text_color(MUTED)
                            .test_id("migration-intent-running-note"),
                    ),
            ),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(panel_button(
                    "migration-intent-running-cancel",
                    "Cancel",
                    move || {
                        cancel_ui.request_migration_intent_cancel();
                    },
                ))
                .child(panel_button(
                    "migration-intent-running-close",
                    "Close",
                    move || {
                        close_ui.request_migration_intent_cancel();
                        close_ui.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                )),
        )
}

fn outcome_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let state = ui.migration_intent_view();
    let title_state = state;
    let message_state = state;
    let recheck_ui = ui.clone();
    let close_ui = ui;
    view()
        .test_id("migration-intent-outcome-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .p(px(16.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || match title_state.get() {
                MigrationIntentView::Outcome(outcome) => outcome.title().to_owned(),
                _ => String::new(),
            })
            .text_size(px(18.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(TEXT)
            .test_id("migration-intent-outcome-title"),
        )
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                text(move || match message_state.get() {
                    MigrationIntentView::Outcome(outcome) => outcome.message().to_owned(),
                    _ => String::new(),
                })
                .text_size(px(13.0))
                .text_color(TEXT)
                .test_id("migration-intent-outcome-message"),
            ),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(panel_button(
                    "migration-intent-recheck",
                    "Check data locations",
                    move || {
                        recheck_ui.recheck_after_migration_intent();
                    },
                ))
                .child(panel_button("migration-intent-close", "Close", move || {
                    close_ui.invalidate();
                    panel_open.set(false);
                    current_route.set(HOME_ROUTE_ID);
                })),
        )
}

pub(super) fn migration_intent_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let state = ui.migration_intent_view();
    let confirm_view = state;
    let running_view = state;
    let outcome_view = state;
    let confirm_ui = ui.clone();
    let running_ui = ui.clone();
    let outcome_ui = ui;
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .child(when(
            move || matches!(confirm_view.get(), MigrationIntentView::Confirm(_)),
            move || confirm_surface(confirm_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || matches!(running_view.get(), MigrationIntentView::Running),
            move || running_surface(running_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || matches!(outcome_view.get(), MigrationIntentView::Outcome(_)),
            move || outcome_surface(outcome_ui.clone(), panel_open, current_route),
        ))
}
