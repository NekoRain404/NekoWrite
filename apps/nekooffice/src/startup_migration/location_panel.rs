//! Read-only startup data-location diagnostic panel rendering and bounded
//! creation/observation surface switching.

use nsh_core::prelude::*;

use super::discovery::DiscoveryUi;
use super::location_rows::location_rows_section;
use super::root_creation_panel::{
    confirm_surface, observation_surface, outcome_surface, running_surface,
};
use super::root_creation_result::{CreationView, ObservationView};
use super::{BORDER, MUTED, PANEL, TEXT, panel_button};
use crate::route::HOME_ROUTE_ID;

fn check_surface(
    ui: DiscoveryUi,
    warnings: Vec<String>,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let rows = ui.rows();
    let summary = ui.summary();
    let retry_ui = ui.clone();
    let close_ui = ui.clone();
    let cancel_ui = ui.clone();
    let create_condition_ui = ui.clone();
    let observe_condition_ui = ui.clone();
    let observe_action_ui = ui.clone();
    let create_action_ui = ui;
    view()
        .test_id("data-location-panel")
        .flex_col()
        // The panel takes the remaining window height so a long path or
        // failure detail scrolls inside the rows viewport instead of pushing
        // the controls out of the 960x640 window.
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .p(px(16.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text("Check data locations")
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("data-location-panel-title"),
        )
        .child(
            text("Read-only check of the two proposed data locations and the pending migration intent marker. Nothing is selected, verified, created, or migrated.")
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("data-location-panel-note"),
        )
        .child(
            text(move || summary.get())
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("data-location-summary"),
        )
        .child(each(
            move || warnings.clone(),
            |warning: &String| warning.clone(),
            |warning, _| {
                text(move || warning.get())
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("data-location-warning")
            },
        ))
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    view()
                        .flex_col()
                        .gap(px(10.0))
                        .child(location_rows_section(rows)),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(when(
                    move || create_condition_ui.can_offer_create(),
                    move || {
                        let create = create_action_ui.clone();
                        panel_button(
                            "create-empty-root",
                            "Create empty data folder…",
                            move || {
                                create.begin_confirmation();
                            },
                        )
                    },
                ))
                .child(when(
                    move || observe_condition_ui.can_offer_observe(),
                    move || {
                        let observe = observe_action_ui.clone();
                        panel_button(
                            "observe-existing-root",
                            "Observe existing data folder…",
                            move || {
                                observe.begin_observation();
                            },
                        )
                    },
                ))
                .child(panel_button("data-location-retry", "Retry", move || {
                    retry_ui.retry();
                }))
                .child(panel_button("data-location-close", "Close", move || {
                    close_ui.invalidate();
                    panel_open.set(false);
                    current_route.set(HOME_ROUTE_ID);
                }))
                .child(panel_button("data-location-cancel", "Cancel", move || {
                    cancel_ui.invalidate();
                    panel_open.set(false);
                    current_route.set(HOME_ROUTE_ID);
                })),
        )
}

pub(super) fn location_panel(
    ui: DiscoveryUi,
    warnings: Vec<String>,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let view_mode = ui.creation_view();
    let observation_mode = ui.observation_view();
    let check_ui = ui.clone();
    let confirm_ui = ui.clone();
    let running_ui = ui.clone();
    let outcome_ui = ui.clone();
    let observation_ui = ui.clone();
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .child(when(
            move || {
                matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Idle)
            },
            move || {
                check_surface(
                    check_ui.clone(),
                    warnings.clone(),
                    panel_open,
                    current_route,
                )
            },
        ))
        .child(when(
            move || {
                matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Confirm(_))
            },
            move || confirm_surface(confirm_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || {
                matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Running)
            },
            move || running_surface(running_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || {
                matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Outcome(_))
            },
            move || outcome_surface(outcome_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || !matches!(observation_mode.get(), ObservationView::Idle),
            move || observation_surface(observation_ui.clone(), panel_open, current_route),
        ))
}
