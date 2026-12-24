//! Rendering for VerifiedRoot confirmation, running, outcome, persistent
//! ready and invalid surfaces. All actions delegate to DiscoveryUi.

use nsh_base::button;
use nsh_core::prelude::*;

use super::discovery::DiscoveryUi;
use super::location_rows::location_rows_from;
use super::verified_root_result::{
    CLOSE_LABEL, CONFIRM_CANCEL, INVALID_STATUS, READY_STATUS, RECHECK_LABEL, RETRY_LABEL,
    RUNNING_CANCEL, RUNNING_CANCEL_REQUESTED, RUNNING_CLOSE, RUNNING_MESSAGE, RUNNING_TITLE,
    VerifiedRootPresentation, VerifiedRootView,
};
use super::{BORDER, MUTED, PANEL, TEXT, panel_button};
use crate::route::HOME_ROUTE_ID;

fn surface_text(test_id: &'static str, text_fn: impl Fn() -> String + 'static) -> impl IntoElement {
    text(text_fn)
        .text_size(px(13.0))
        .text_color(TEXT)
        .test_id(test_id)
}

fn action_button(
    test_id: &'static str,
    label: impl Fn() -> String + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .disabled(disabled)
        .on_press(on_press)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(text(label).text_size(px(13.0)).text_color(TEXT))
}

pub(super) fn confirm_surface(ui: DiscoveryUi) -> impl IntoElement {
    let view_signal = ui.verified_root_view();
    let title_view = view_signal;
    let target_view = view_signal;
    let impact_view = view_signal;
    let action_view = view_signal;
    let rows_view = view_signal;
    let confirm_ui = ui.clone();
    let cancel_ui = ui;
    view()
        .test_id("verified-root-confirm-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(surface_text(
            "verified-root-confirm-title",
            move || match title_view.get() {
                VerifiedRootView::Confirm(confirm) => confirm.title().to_owned(),
                _ => String::new(),
            },
        ))
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    view().flex_col().gap(px(10.0)).child(location_rows_from(
                        move || match rows_view.get() {
                            VerifiedRootView::Confirm(confirm) => confirm.rows,
                            _ => Vec::new(),
                        },
                    )),
                ),
        )
        .child(surface_text(
            "verified-root-confirm-target",
            move || match target_view.get() {
                VerifiedRootView::Confirm(confirm) => confirm.target,
                _ => String::new(),
            },
        ))
        .child(surface_text(
            "verified-root-confirm-impact",
            move || match impact_view.get() {
                VerifiedRootView::Confirm(confirm) => confirm.impact().to_owned(),
                _ => String::new(),
            },
        ))
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(action_button(
                    "verified-root-confirm",
                    move || match action_view.get() {
                        VerifiedRootView::Confirm(confirm) => confirm.action().to_owned(),
                        _ => String::new(),
                    },
                    || false,
                    move || confirm_ui.confirm_verified_root_authorization(),
                ))
                .child(panel_button(
                    "verified-root-confirm-cancel",
                    CONFIRM_CANCEL,
                    move || cancel_ui.cancel_verified_root_confirmation(),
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
    let message_ui = ui;
    let cancel_requested = message_ui.verified_root_cancel_requested();
    view()
        .test_id("verified-root-running-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(
            text(RUNNING_TITLE)
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("verified-root-running-title"),
        )
        .child(
            text(move || {
                if cancel_requested.get() {
                    RUNNING_CANCEL_REQUESTED
                } else {
                    RUNNING_MESSAGE
                }
            })
            .text_size(px(13.0))
            .text_color(TEXT)
            .test_id("verified-root-running-message"),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(panel_button(
                    "verified-root-running-cancel",
                    RUNNING_CANCEL,
                    move || cancel_ui.request_verified_root_cancel(),
                ))
                .child(panel_button(
                    "verified-root-running-close",
                    RUNNING_CLOSE,
                    move || {
                        close_ui.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                )),
        )
}

pub(super) fn outcome_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
) -> impl IntoElement {
    let kind_view = ui.verified_root_view();
    let message_view = kind_view;
    let retry_condition = kind_view;
    let retry_disabled_ui = ui.clone();
    let retry_action_ui = ui.clone();
    let close_ui = ui;
    view()
        .test_id("verified-root-result-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(surface_text(
            "verified-root-result-kind",
            move || match kind_view.get() {
                VerifiedRootView::Outcome(outcome) => outcome.kind.label().to_owned(),
                _ => String::new(),
            },
        ))
        .child(surface_text(
            "verified-root-result-message",
            move || match message_view.get() {
                VerifiedRootView::Outcome(outcome) => outcome.message,
                _ => String::new(),
            },
        ))
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(when(
                    move || {
                        matches!(
                            retry_condition.get(),
                            VerifiedRootView::Outcome(outcome) if outcome.can_retry
                        )
                    },
                    move || {
                        let disabled_ui = retry_disabled_ui.clone();
                        let action_ui = retry_action_ui.clone();
                        action_button(
                            "verified-root-retry",
                            || RETRY_LABEL.to_owned(),
                            move || !disabled_ui.retry_verified_root_available(),
                            move || action_ui.retry_verified_root(),
                        )
                    },
                ))
                .child(panel_button(
                    "verified-root-close",
                    CLOSE_LABEL,
                    move || {
                        close_ui.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                )),
        )
}

pub(super) fn persistent_panel(ui: DiscoveryUi) -> impl IntoElement {
    let presentation = ui.verified_root_presentation();
    let ready_presentation = presentation;
    let target_presentation = presentation;
    let recheck_disabled_ui = ui.clone();
    let recheck_action_ui = ui;
    view()
        .flex_col()
        .gap(px(8.0))
        .child(when(
            move || {
                matches!(
                    ready_presentation.get(),
                    VerifiedRootPresentation::Ready { .. }
                )
            },
            move || {
                view()
                    .test_id("verified-root-ready-panel")
                    .flex_col()
                    .gap(px(4.0))
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(BORDER)
                    .bg(PANEL)
                    .child(
                        text(READY_STATUS)
                            .text_size(px(12.0))
                            .text_color(TEXT)
                            .test_id("root-ready-status"),
                    )
                    .child(surface_text(
                        "root-ready-target",
                        move || match target_presentation.get() {
                            VerifiedRootPresentation::Ready { target } => target,
                            _ => String::new(),
                        },
                    ))
                    .child({
                        let disabled_ui = recheck_disabled_ui.clone();
                        let action_ui = recheck_action_ui.clone();
                        action_button(
                            "root-recheck",
                            || RECHECK_LABEL.to_owned(),
                            move || !disabled_ui.can_recheck_verified_root(),
                            move || action_ui.recheck_verified_root(),
                        )
                    })
            },
        ))
        .child(when(
            move || matches!(presentation.get(), VerifiedRootPresentation::Invalid),
            move || {
                view()
                    .test_id("verified-root-invalid-panel")
                    .flex_col()
                    .gap(px(4.0))
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(BORDER)
                    .bg(PANEL)
                    .child(
                        text(INVALID_STATUS)
                            .text_size(px(12.0))
                            .text_color(MUTED)
                            .test_id("root-invalid-status"),
                    )
            },
        ))
}
