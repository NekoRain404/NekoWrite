//! Read-only startup data-location diagnostic panel rendering.

use nsh_core::prelude::*;

use super::discovery::{DiscoveryUi, PanelRow, RowStatus};
use super::panel_button;
use super::{BORDER, CANVAS, MUTED, PANEL, TEXT};
use crate::route::HOME_ROUTE_ID;

fn location_row(row: ReadSignal<PanelRow>) -> impl IntoElement {
    let static_row = row.get_untracked();
    let test_id = if static_row.id == "config" {
        "data-location-config-failed".to_owned()
    } else {
        format!("data-location-row-{}", static_row.id)
    };
    let status_id = format!("data-location-status-{}", static_row.id);
    let path_id = format!("data-location-path-{}", static_row.id);
    let detail_id = format!("data-location-detail-{}", static_row.id);
    view()
        .test_id(&test_id)
        .flex_col()
        .gap(px(4.0))
        .p(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(CANVAS)
        .child(
            text(move || row.get().label.clone())
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT),
        )
        .child(
            text(move || row.get().path.clone())
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id(&path_id),
        )
        .child(
            text(move || row.get().status.label())
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id(&status_id),
        )
        .child(
            text(move || match row.get().status {
                RowStatus::Failed(ref detail) => detail.clone(),
                _ => String::new(),
            })
            .text_size(px(11.0))
            .text_color(MUTED)
            .test_id(&detail_id),
        )
}

pub(super) fn location_panel(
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
                        .child(each(
                            move || rows.get(),
                            |row: &PanelRow| row.id.clone(),
                            |row, _| location_row(row),
                        )),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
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
