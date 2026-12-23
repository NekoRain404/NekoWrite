//! Rendering for the bounded fresh-root confirmation, running and result
//! surfaces. All actions delegate to `DiscoveryUi` creation methods.

use nsh_core::prelude::*;

use super::discovery::DiscoveryUi;
use super::location_rows::location_rows_from;
use super::root_creation::CONFIRM_IMPACT_TEXT;
use super::root_creation_result::{CreationOutcomeView, CreationView, ObservationView};
use super::{MUTED, TEXT, panel_button};
use crate::route::HOME_ROUTE_ID;

fn surface_text(test_id: &'static str, text_fn: impl Fn() -> String + 'static) -> impl IntoElement {
    text(text_fn)
        .text_size(px(13.0))
        .text_color(TEXT)
        .test_id(test_id)
}

pub(super) fn confirm_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let view_signal = ui.creation_view();
    let rows_view = view_signal;
    let target_view = view_signal;
    let confirm_ui = ui.clone();
    let cancel_ui = ui.clone();
    let retry_ui = ui.clone();
    let close_ui = ui.clone();
    let cancel_close_ui = ui;
    view()
        .test_id("create-root-confirm-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(
            text("Create empty data folder")
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("create-root-confirm-title"),
        )
        .child(
            text("Only the checked locations and one bounded target are shown. Nothing is opened or connected.")
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("create-root-confirm-note"),
        )
        .child(scroll().flex_1().min_h(px(0.0)).child(
            view().flex_col().gap(px(10.0)).child(location_rows_from(move || {
                match rows_view.get() {
                    CreationView::Confirm(confirm) => confirm.rows,
                    _ => Vec::new(),
                }
            })),
        ))
        .child(
            view()
                .flex_col()
                .gap(px(4.0))
                .child(
                    text("Single target")
                        .text_size(px(12.0))
                        .text_color(MUTED),
                )
                .child(surface_text("create-root-confirm-target", move || {
                    match target_view.get() {
                        CreationView::Confirm(confirm) => confirm.target,
                        _ => String::new(),
                    }
                })),
        )
        .child(surface_text("create-root-confirm-impact", || {
            CONFIRM_IMPACT_TEXT.to_owned()
        }))
        .child(surface_text("create-root-confirm-boundary", || {
            "Missing parent folders are not created, and no settings, database, indexes, files, migration or services are opened or connected.".to_owned()
        }))
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(panel_button("create-root-confirm", "Confirm", move || {
                    confirm_ui.confirm_creation();
                }))
                .child(panel_button(
                    "create-root-confirm-cancel",
                    "Cancel",
                    move || {
                        cancel_ui.cancel_confirmation();
                    },
                ))
                .child(panel_button(
                    "data-location-retry",
                    "Retry check",
                    {
                        let retry = retry_ui.clone();
                        move || retry.retry()
                    },
                ))
                .child(panel_button(
                    "data-location-close",
                    "Close",
                    {
                        let close = close_ui.clone();
                        move || {
                            close.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        }
                    },
                ))
                .child(panel_button(
                    "data-location-cancel",
                    "Cancel check",
                    {
                        let cancel = cancel_close_ui.clone();
                        move || {
                            cancel.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        }
                    },
                )),
        )
}

pub(super) fn running_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let cancel_ui = ui.clone();
    let close_ui = ui.clone();
    let running_retry_ui = ui.clone();
    let running_cancel_close_ui = ui;
    let cancel_requested = cancel_ui.creation_cancel_requested();
    view()
        .test_id("create-root-running-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(
            text("Creating empty data folder")
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("create-root-running-title"),
        )
        .child(
            text(move || {
                if cancel_requested.get() {
                    "Cancellation requested; waiting for the creation operation to stop…"
                } else {
                    "Creating the single empty folder and its root record…"
                }
            })
            .text_size(px(13.0))
            .text_color(TEXT)
            .test_id("create-root-running-message"),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(panel_button(
                    "create-root-running-cancel",
                    "Cancel",
                    move || {
                        cancel_ui.request_creation_cancel();
                    },
                ))
                .child(panel_button("create-root-running-close", "Close", {
                    let close = close_ui.clone();
                    move || {
                        close.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    }
                }))
                .child(panel_button("data-location-retry", "Retry check", {
                    let retry = running_retry_ui.clone();
                    move || retry.retry()
                }))
                .child(panel_button("data-location-cancel", "Cancel check", {
                    let cancel = running_cancel_close_ui.clone();
                    move || {
                        cancel.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    }
                })),
        )
}

pub(super) fn outcome_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let view_signal = ui.creation_view();
    let kind_view = view_signal;
    let message_view = view_signal;
    let retry_condition = view_signal;
    let retry_ui = ui.clone();
    let close_ui = ui;
    view()
        .test_id("create-root-result-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(surface_text("create-root-result-kind", move || {
            match kind_view.get() {
                CreationView::Outcome(outcome) => outcome.kind.label().to_owned(),
                _ => String::new(),
            }
        }))
        .child(surface_text("create-root-result-message", move || {
            match message_view.get() {
                CreationView::Outcome(outcome) => outcome.message,
                _ => String::new(),
            }
        }))
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(when(
                    move || {
                        matches!(
                            retry_condition.get(),
                            CreationView::Outcome(CreationOutcomeView {
                                can_retry: true,
                                ..
                            })
                        )
                    },
                    move || {
                        let retry = retry_ui.clone();
                        panel_button("create-root-retry", "Retry", move || {
                            retry.retry();
                        })
                    },
                ))
                .child(panel_button("create-root-close", "Close", move || {
                    close_ui.invalidate();
                    panel_open.set(false);
                    current_route.set(HOME_ROUTE_ID);
                })),
        )
        .child(
            text("This result is a limited structural report only; it does not connect settings, documents or services.")
                .text_size(px(11.0))
                .text_color(MUTED)
                .test_id("create-root-result-boundary"),
        )
}

pub(super) fn observation_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let view_signal = ui.observation_view();
    let running_view = view_signal;
    let kind_view = view_signal;
    let message_view = view_signal;
    let running_close_ui = ui.clone();
    let close_ui = ui.clone();
    let retry_ui = ui;
    view()
        .test_id("observe-root-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(
            text("Observe existing data folder (read-only)")
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("observe-root-title"),
        )
        .child(when(
            move || matches!(running_view.get(), ObservationView::Running),
            move || {
                let close = running_close_ui.clone();
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(surface_text("observe-root-running-message", || {
                        "Reading the existing folder record structure without creating or changing anything…".to_owned()
                    }))
                    .child(panel_button(
                        "observe-root-running-close",
                        "Close",
                        move || {
                            close.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        },
                    ))
            },
        ))
        .child(when(
            move || matches!(kind_view.get(), ObservationView::Outcome(_)),
            move || {
                let retry = retry_ui.clone();
                let close = close_ui.clone();
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(surface_text("observe-root-result-kind", move || {
                        match kind_view.get() {
                            ObservationView::Outcome(outcome) => outcome.kind.label().to_owned(),
                            _ => String::new(),
                        }
                    }))
                    .child(surface_text("observe-root-result-message", move || {
                        match message_view.get() {
                            ObservationView::Outcome(outcome) => outcome.message,
                            _ => String::new(),
                        }
                    }))
                    .child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(panel_button("observe-root-retry", "Retry", move || {
                                retry.retry();
                            }))
                            .child(panel_button("observe-root-close", "Close", move || {
                                close.invalidate();
                                panel_open.set(false);
                                current_route.set(HOME_ROUTE_ID);
                            })),
                    )
                    .child(
                        text("Observation is a read-only structural report only; it grants no service permission and is not a creation receipt.")
                            .text_size(px(11.0))
                            .text_color(MUTED)
                            .test_id("observe-root-boundary"),
                    )
            },
        ))
}
