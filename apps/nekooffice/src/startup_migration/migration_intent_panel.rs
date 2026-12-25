//! Rendering for the pending migration intent confirmation, running and
//! outcome surfaces. All actions delegate to `DiscoveryUi`; no IO lives here.

use nekooffice_localization::{Message, MessageId};
use nsh_core::prelude::*;

use super::discovery::DiscoveryUi;
use super::migration_intent_result::{MigrationIntentView, outcome_title_message_id};
use super::wiring::{localized_panel_button, localized_panel_button_enabled_on_missing};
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

fn path_block(
    label_id: &'static str,
    label: MessageId,
    value_id: &'static str,
    state: Signal<MigrationIntentView>,
    locale: LocaleService,
    pick: impl Fn(&super::migration_intent_result::ConfirmView) -> String + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(2.0))
        .child(
            text(move || message_text(locale, Message::new(label)))
                .whitespace_normal()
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
    locale: LocaleService,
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
            text(move || {
                message_text(locale, Message::new(MessageId::MigrationIntentConfirmTitle))
            })
            .whitespace_normal()
            .text_size(px(18.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(TEXT)
            .test_id("migration-intent-confirm-title"),
        )
        .child(
            text(move || message_text(locale, Message::new(MessageId::MigrationIntentConfirmNote)))
                .whitespace_normal()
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
                        MessageId::StartupLegacyFolderUnverified,
                        "migration-intent-source",
                        state,
                        locale,
                        |confirm| confirm.source_display.clone(),
                    ))
                    .child(path_block(
                        "migration-intent-target-label",
                        MessageId::MigrationIntentTargetLabel,
                        "migration-intent-target",
                        state,
                        locale,
                        |confirm| confirm.target_display.clone(),
                    ))
                    .child(path_block(
                        "migration-intent-marker-label",
                        MessageId::MigrationIntentMarkerLabel,
                        "migration-intent-marker",
                        state,
                        locale,
                        |confirm| confirm.marker_display.clone(),
                    ))
                    .child(
                        text(move || {
                            message_text(locale, Message::new(MessageId::MigrationIntentImpact))
                        })
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("migration-intent-impact"),
                    ),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(localized_panel_button(
                    locale,
                    "migration-intent-confirm",
                    MessageId::MigrationIntentConfirmAction,
                    move || {
                        record_ui.confirm_migration_intent();
                    },
                ))
                .child(localized_panel_button(
                    locale,
                    "migration-intent-confirm-cancel",
                    MessageId::DataLocationCancel,
                    move || {
                        cancel_ui.cancel_migration_intent_confirmation();
                    },
                ))
                .child(localized_panel_button_enabled_on_missing(
                    locale,
                    "data-location-close",
                    MessageId::Close,
                    move || {
                        close_ui.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                )),
        )
}

fn running_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
    locale: LocaleService,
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
            text(move || {
                message_text(locale, Message::new(MessageId::MigrationIntentRunningTitle))
            })
            .whitespace_normal()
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
                            message_text(
                                locale,
                                Message::new(if cancel_requested.get() {
                                    MessageId::MigrationIntentRunningCancelRequested
                                } else {
                                    MessageId::MigrationIntentRunningMessage
                                }),
                            )
                        },
                    ))
                    .child(
                        text(move || {
                            message_text(locale, Message::new(MessageId::StartupRunningNoteWrite))
                        })
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("migration-intent-running-note"),
                    ),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(localized_panel_button(
                    locale,
                    "migration-intent-running-cancel",
                    MessageId::DataLocationCancel,
                    move || {
                        cancel_ui.request_migration_intent_cancel();
                    },
                ))
                .child(localized_panel_button_enabled_on_missing(
                    locale,
                    "migration-intent-running-close",
                    MessageId::Close,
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
    locale: LocaleService,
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
                MigrationIntentView::Outcome(outcome) => {
                    message_text(locale, Message::new(outcome_title_message_id(outcome)))
                }
                _ => String::new(),
            })
            .whitespace_normal()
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
                .whitespace_normal()
                .text_size(px(13.0))
                .text_color(TEXT)
                .test_id("migration-intent-outcome-message"),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(localized_panel_button(
                    locale,
                    "migration-intent-recheck",
                    MessageId::HomeCheckDataLocations,
                    move || {
                        recheck_ui.recheck_after_migration_intent();
                    },
                ))
                .child(localized_panel_button_enabled_on_missing(
                    locale,
                    "migration-intent-close",
                    MessageId::Close,
                    move || {
                        close_ui.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                )),
        )
}

pub(super) fn migration_intent_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
    locale: LocaleService,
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
            move || confirm_surface(confirm_ui.clone(), panel_open, current_route, locale),
        ))
        .child(when(
            move || matches!(running_view.get(), MigrationIntentView::Running),
            move || running_surface(running_ui.clone(), panel_open, current_route, locale),
        ))
        .child(when(
            move || matches!(outcome_view.get(), MigrationIntentView::Outcome(_)),
            move || outcome_surface(outcome_ui.clone(), panel_open, current_route, locale),
        ))
}
