//! Rendering for the bounded fresh-root confirmation, running and result
//! surfaces. All actions delegate to `DiscoveryUi` creation methods.

use nekooffice_localization::{Message, MessageId};
use nsh_core::prelude::*;

#[path = "root_creation_locale_view.rs"]
mod locale_view;

use super::TEXT;
use super::discovery::DiscoveryUi;
use super::location_rows::location_rows_from;
use super::root_creation_result::{CreationOutcomeView, CreationView};
use super::wiring::localized_panel_button;
use crate::localization::LocaleService;
use crate::route::HOME_ROUTE_ID;

fn surface_text(test_id: &'static str, text_fn: impl Fn() -> String + 'static) -> impl IntoElement {
    text(text_fn)
        .whitespace_normal()
        .text_size(px(13.0))
        .text_color(TEXT)
        .test_id(test_id)
}

pub(super) fn confirm_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
    locale: LocaleService,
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
        .min_h(px(16.0))
        .gap(px(10.0))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(locale_view::title(
                        locale,
                        "create-root-confirm-title",
                        MessageId::StartupCreateTitle,
                    ))
                    .child(locale_view::muted(
                        locale,
                        "create-root-confirm-note",
                        MessageId::StartupCreateNote,
                    ))
                    .child(
                        view()
                            .flex_col()
                            .gap(px(10.0))
                            .child(location_rows_from(move || match rows_view.get() {
                                CreationView::Confirm(confirm) => confirm.rows,
                                _ => Vec::new(),
                            })),
                    )
                    .child(
                        view()
                            .flex_col()
                            .gap(px(4.0))
                            .child(locale_view::muted_plain(
                                locale,
                                MessageId::StartupCreateSingleTarget,
                            ))
                            .child(surface_text("create-root-confirm-target", move || {
                                match target_view.get() {
                                    CreationView::Confirm(confirm) => confirm.target,
                                    _ => String::new(),
                                }
                            })),
                    )
                    .child(locale_view::body(
                        locale,
                        "create-root-confirm-impact",
                        MessageId::StartupCreateImpact,
                    ))
                    .child(locale_view::body(
                        locale,
                        "create-root-confirm-boundary",
                        MessageId::StartupCreateBoundary,
                    )),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(localized_panel_button(
                    locale,
                    "create-root-confirm",
                    MessageId::StartupConfirm,
                    move || {
                        confirm_ui.confirm_creation();
                    },
                ))
                .child(localized_panel_button(
                    locale,
                    "create-root-confirm-cancel",
                    MessageId::DataLocationCancel,
                    move || {
                        cancel_ui.cancel_confirmation();
                    },
                ))
                .child(localized_panel_button(
                    locale,
                    "data-location-retry",
                    MessageId::StartupRetryCheck,
                    {
                        let retry = retry_ui.clone();
                        move || retry.retry()
                    },
                ))
                .child(locale_view::escape_button(
                    locale,
                    "data-location-close",
                    MessageId::Close,
                    {
                        let close = close_ui.clone();
                        move || {
                            close.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        }
                    },
                ))
                .child(localized_panel_button(
                    locale,
                    "data-location-cancel",
                    MessageId::StartupCancelCheck,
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
    locale: LocaleService,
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
        .min_h(px(16.0))
        .gap(px(10.0))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(locale_view::title(
                        locale,
                        "create-root-running-title",
                        MessageId::StartupCreateRunningTitle,
                    ))
                    .child(locale_view::body_message(
                        locale,
                        "create-root-running-message",
                        move || {
                            Message::new(if cancel_requested.get() {
                                MessageId::StartupCreateCancelRequested
                            } else {
                                MessageId::StartupCreateRunningMessage
                            })
                        },
                    )),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(localized_panel_button(
                    locale,
                    "create-root-running-cancel",
                    MessageId::DataLocationCancel,
                    move || {
                        cancel_ui.request_creation_cancel();
                    },
                ))
                .child(locale_view::escape_button(
                    locale,
                    "create-root-running-close",
                    MessageId::Close,
                    {
                        let close = close_ui.clone();
                        move || {
                            close.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        }
                    },
                ))
                .child(localized_panel_button(
                    locale,
                    "data-location-retry",
                    MessageId::StartupRetryCheck,
                    {
                        let retry = running_retry_ui.clone();
                        move || retry.retry()
                    },
                ))
                .child(localized_panel_button(
                    locale,
                    "data-location-cancel",
                    MessageId::StartupCancelCheck,
                    {
                        let cancel = running_cancel_close_ui.clone();
                        move || {
                            cancel.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        }
                    },
                )),
        )
}

pub(super) fn outcome_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
    locale: LocaleService,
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
        .min_h(px(16.0))
        .gap(px(10.0))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(locale_view::body_message(
                        locale,
                        "create-root-result-kind",
                        move || {
                            Message::new(match kind_view.get() {
                                CreationView::Outcome(outcome) => outcome.kind.message_id(),
                                _ => MessageId::StartupKindUncertain,
                            })
                        },
                    ))
                    .child(surface_text(
                        "create-root-result-message",
                        move || match message_view.get() {
                            CreationView::Outcome(outcome) => outcome.message,
                            _ => String::new(),
                        },
                    ))
                    .child(locale_view::boundary(
                        locale,
                        "create-root-result-boundary",
                        MessageId::StartupCreateResultBoundary,
                    )),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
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
                        localized_panel_button(
                            locale,
                            "create-root-retry",
                            MessageId::DataLocationRetry,
                            move || {
                                retry.retry();
                            },
                        )
                    },
                ))
                .child(locale_view::escape_button(
                    locale,
                    "create-root-close",
                    MessageId::Close,
                    move || {
                        close_ui.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                )),
        )
}

pub(super) use locale_view::observation_surface;
