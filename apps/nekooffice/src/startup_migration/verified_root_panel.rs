//! Rendering for VerifiedRoot confirmation, running, outcome, persistent
//! ready and invalid surfaces. All actions delegate to DiscoveryUi.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use super::discovery::DiscoveryUi;
use super::location_rows::location_rows_from;
use super::verified_root_result::{VerifiedRootPresentation, VerifiedRootView};
use super::{BORDER, MUTED, PANEL, TEXT};
use crate::localization::LocaleService;
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;

fn message_text(locale: LocaleService, message: Message) -> String {
    text_for(&locale.snapshot_signal().get(), message)
}

fn surface_text(test_id: &'static str, text_fn: impl Fn() -> String + 'static) -> impl IntoElement {
    text(text_fn)
        .whitespace_normal()
        .text_size(px(13.0))
        .text_color(TEXT)
        .test_id(test_id)
}

pub(in crate::startup_migration) fn action_button(
    test_id: &'static str,
    label: impl Fn() -> String + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .disabled(disabled)
        .on_press(on_press)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(label)
                .whitespace_normal()
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}

pub(super) fn confirm_surface(ui: DiscoveryUi, locale: LocaleService) -> impl IntoElement {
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
                VerifiedRootView::Confirm(confirm) => {
                    message_text(locale, Message::new(confirm.title_id()))
                }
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
                VerifiedRootView::Confirm(confirm) => {
                    message_text(locale, Message::new(confirm.impact_id()))
                }
                _ => String::new(),
            },
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(action_button(
                    "verified-root-confirm",
                    move || match action_view.get() {
                        VerifiedRootView::Confirm(confirm) => {
                            message_text(locale, Message::new(confirm.action_id()))
                        }
                        _ => String::new(),
                    },
                    || false,
                    move || confirm_ui.confirm_verified_root_authorization(),
                ))
                .child(action_button(
                    "verified-root-confirm-cancel",
                    move || message_text(locale, Message::new(MessageId::DataLocationCancel)),
                    || false,
                    move || cancel_ui.cancel_verified_root_confirmation(),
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
    let message_ui = ui;
    let cancel_requested = message_ui.verified_root_cancel_requested();
    view()
        .test_id("verified-root-running-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        text(move || {
                            message_text(locale, Message::new(MessageId::VerifiedRunningTitle))
                        })
                        .whitespace_normal()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(TEXT)
                        .test_id("verified-root-running-title"),
                    )
                    .child(surface_text("verified-root-running-message", move || {
                        message_text(
                            locale,
                            Message::new(if cancel_requested.get() {
                                MessageId::VerifiedRunningCancelRequested
                            } else {
                                MessageId::VerifiedRunningMessage
                            }),
                        )
                    })),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(action_button(
                    "verified-root-running-cancel",
                    move || message_text(locale, Message::new(MessageId::DataLocationCancel)),
                    || false,
                    move || cancel_ui.request_verified_root_cancel(),
                ))
                .child(action_button(
                    "verified-root-running-close",
                    move || message_text(locale, Message::new(MessageId::Close)),
                    || false,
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
    locale: LocaleService,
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
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(surface_text(
                        "verified-root-result-kind",
                        move || match kind_view.get() {
                            VerifiedRootView::Outcome(outcome) => {
                                message_text(locale, Message::new(outcome.kind.message_id()))
                            }
                            _ => String::new(),
                        },
                    ))
                    .child(surface_text(
                        "verified-root-result-message",
                        move || match message_view.get() {
                            VerifiedRootView::Outcome(outcome) => outcome.message,
                            _ => String::new(),
                        },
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
                            VerifiedRootView::Outcome(outcome) if outcome.can_retry
                        )
                    },
                    move || {
                        let disabled_ui = retry_disabled_ui.clone();
                        let action_ui = retry_action_ui.clone();
                        action_button(
                            "verified-root-retry",
                            move || {
                                message_text(locale, Message::new(MessageId::DataLocationRetry))
                            },
                            move || !disabled_ui.retry_verified_root_available(),
                            move || action_ui.retry_verified_root(),
                        )
                    },
                ))
                .child(action_button(
                    "verified-root-close",
                    move || message_text(locale, Message::new(MessageId::Close)),
                    || false,
                    move || {
                        close_ui.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                )),
        )
}

pub(super) fn persistent_panel(ui: DiscoveryUi, locale: LocaleService) -> impl IntoElement {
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
                        text(move || {
                            message_text(locale, Message::new(MessageId::VerifiedReadyStatus))
                        })
                        .whitespace_normal()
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
                            move || message_text(locale, Message::new(MessageId::VerifiedRecheck)),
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
                        text(move || {
                            message_text(locale, Message::new(MessageId::VerifiedInvalidStatus))
                        })
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("root-invalid-status"),
                    )
            },
        ))
}
