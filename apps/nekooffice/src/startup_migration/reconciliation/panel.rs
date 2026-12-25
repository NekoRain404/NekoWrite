//! Rendering for the read-only pending migration intent review panel: frozen
//! current paths, running notice and finite outcome/record fields. All actions
//! delegate to `DiscoveryUi`; no IO lives here.

use nekooffice_localization::{Message, MessageId};
use nekooffice_migration::reconciliation::RecordedIntentSummary;
use nsh_core::prelude::*;

use super::super::diagnostic_copy::{copy_feedback_section, copy_review_action_button};
use super::super::diagnostic_report::CopySurface;
use super::super::discovery::DiscoveryUi;
use super::super::wiring::{localized_panel_button, localized_panel_button_enabled_on_missing};
use super::super::{BORDER, MUTED, PANEL, TEXT};
use super::result::{ReconciliationPaths, ReconciliationView};
use crate::localization::LocaleService;
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;

fn message_text(locale: LocaleService, message: Message) -> String {
    text_for(&locale.snapshot_signal().get(), message)
}

fn labeled_path(
    label_id: &'static str,
    label: MessageId,
    value_id: &'static str,
    state: Signal<ReconciliationView>,
    locale: LocaleService,
    pick: impl Fn(&ReconciliationPaths) -> String + 'static,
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
        .child(
            text(move || match state.get() {
                ReconciliationView::Running(paths) => pick(&paths),
                ReconciliationView::Outcome(paths, _) => pick(&paths),
                ReconciliationView::Idle => String::new(),
            })
            .whitespace_normal()
            .text_size(px(13.0))
            .text_color(TEXT)
            .test_id(value_id),
        )
}

fn record_field(
    state: Signal<ReconciliationView>,
    pick: impl Fn(&RecordedIntentSummary) -> String + 'static,
) -> String {
    match state.get() {
        ReconciliationView::Outcome(_, outcome) => outcome.summary().map(pick).unwrap_or_default(),
        _ => String::new(),
    }
}

fn running_content(locale: LocaleService) -> impl IntoElement {
    view()
        .test_id("reconciliation-running-panel")
        .flex_col()
        .gap(px(6.0))
        .child(
            text(move || {
                message_text(
                    locale,
                    Message::new(MessageId::ReconciliationRunningMessage),
                )
            })
            .whitespace_normal()
            .text_size(px(13.0))
            .text_color(TEXT)
            .test_id("reconciliation-running-message"),
        )
        .child(
            text(move || message_text(locale, Message::new(MessageId::StartupRunningNoteRead)))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("reconciliation-running-note"),
        )
}

fn outcome_content(state: Signal<ReconciliationView>, locale: LocaleService) -> impl IntoElement {
    let status_state = state;
    let record_condition = state;
    let source_state = state;
    let target_state = state;
    let format_state = state;
    let confirmation_state = state;
    view()
        .test_id("reconciliation-outcome-panel")
        .flex_col()
        .gap(px(6.0))
        .child(
            text(move || match status_state.get() {
                ReconciliationView::Outcome(_, outcome) => outcome.message().to_owned(),
                _ => String::new(),
            })
            .whitespace_normal()
            .text_size(px(13.0))
            .text_color(TEXT)
            .test_id("reconciliation-status"),
        )
        .child(when(
            move || {
                matches!(
                    record_condition.get(),
                    ReconciliationView::Outcome(_, outcome) if outcome.summary().is_some()
                )
            },
            move || {
                view()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        text(move || {
                            message_text(
                                locale,
                                Message::new(MessageId::ReconciliationRecordSourceLabel),
                            )
                        })
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("reconciliation-record-source-label"),
                    )
                    .child(
                        text(move || {
                            record_field(source_state, |summary| {
                                summary.source_display().to_owned()
                            })
                        })
                        .whitespace_normal()
                        .text_size(px(13.0))
                        .text_color(TEXT)
                        .test_id("reconciliation-record-source"),
                    )
                    .child(
                        text(move || {
                            message_text(
                                locale,
                                Message::new(MessageId::ReconciliationRecordTargetLabel),
                            )
                        })
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("reconciliation-record-target-label"),
                    )
                    .child(
                        text(move || {
                            record_field(target_state, |summary| {
                                summary.target_display().to_owned()
                            })
                        })
                        .whitespace_normal()
                        .text_size(px(13.0))
                        .text_color(TEXT)
                        .test_id("reconciliation-record-target"),
                    )
                    .child(
                        text(move || {
                            record_field(format_state, move |summary| {
                                message_text(
                                    locale,
                                    Message::with_text(
                                        MessageId::ReconciliationRecordFormat,
                                        "format",
                                        summary.format(),
                                    ),
                                )
                            })
                        })
                        .whitespace_normal()
                        .text_size(px(13.0))
                        .text_color(TEXT)
                        .test_id("reconciliation-record-format"),
                    )
                    .child(
                        text(move || {
                            record_field(confirmation_state, move |summary| {
                                message_text(
                                    locale,
                                    Message::with_text(
                                        MessageId::ReconciliationRecordConfirmation,
                                        "version",
                                        summary.confirmation_version(),
                                    ),
                                )
                            })
                        })
                        .whitespace_normal()
                        .text_size(px(13.0))
                        .text_color(TEXT)
                        .test_id("reconciliation-record-confirmation"),
                    )
            },
        ))
}

pub(in crate::startup_migration) fn reconciliation_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
    locale: LocaleService,
) -> impl IntoElement {
    let state = ui.reconciliation_view();
    let source_state = state;
    let target_state = state;
    let marker_state = state;
    let running_condition = state;
    let outcome_condition = state;
    let outcome_state = state;
    let running_close_ui = ui.clone();
    let recheck_ui = ui.clone();
    let copy_ui = ui.clone();
    let copy_feedback_ui = ui.clone();
    let close_ui = ui;
    view()
        .test_id("reconciliation-panel")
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
            text(move || message_text(locale, Message::new(MessageId::ReconciliationTitle)))
                .whitespace_normal()
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("reconciliation-title"),
        )
        .child(
            text(move || message_text(locale, Message::new(MessageId::ReconciliationNote)))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("reconciliation-note"),
        )
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(labeled_path(
                        "reconciliation-current-source-label",
                        MessageId::ReconciliationCurrentSourceLabel,
                        "reconciliation-current-source",
                        source_state,
                        locale,
                        |paths| paths.source_display.clone(),
                    ))
                    .child(labeled_path(
                        "reconciliation-current-target-label",
                        MessageId::ReconciliationCurrentTargetLabel,
                        "reconciliation-current-target",
                        target_state,
                        locale,
                        |paths| paths.target_display.clone(),
                    ))
                    .child(labeled_path(
                        "reconciliation-marker-label",
                        MessageId::ReconciliationMarkerLabel,
                        "reconciliation-marker-path",
                        marker_state,
                        locale,
                        |paths| paths.marker_display.clone(),
                    ))
                    .child(when(
                        move || matches!(running_condition.get(), ReconciliationView::Running(_)),
                        move || running_content(locale),
                    ))
                    .child(when(
                        move || matches!(outcome_condition.get(), ReconciliationView::Outcome(..)),
                        move || outcome_content(outcome_state, locale),
                    )),
            ),
        )
        .child(when(
            move || matches!(running_condition.get(), ReconciliationView::Running(_)),
            move || {
                let close = running_close_ui.clone();
                view().flex_row().flex_wrap().gap(px(8.0)).child(
                    localized_panel_button_enabled_on_missing(
                        locale,
                        "reconciliation-running-close",
                        MessageId::Close,
                        move || {
                            close.reset_diagnostic_copy();
                            close.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        },
                    ),
                )
            },
        ))
        .child(when(
            move || matches!(outcome_condition.get(), ReconciliationView::Outcome(..)),
            move || {
                let recheck = recheck_ui.clone();
                let copy = copy_ui.clone();
                let feedback_ui = copy_feedback_ui.clone();
                let close = close_ui.clone();
                view()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(copy_review_action_button(
                                copy,
                                "reconciliation-copy-report",
                                locale,
                            ))
                            .child(localized_panel_button(
                                locale,
                                "reconciliation-recheck",
                                MessageId::HomeCheckDataLocations,
                                move || {
                                    recheck.reset_diagnostic_copy();
                                    recheck.recheck_after_reconciliation();
                                },
                            ))
                            .child(localized_panel_button_enabled_on_missing(
                                locale,
                                "reconciliation-close",
                                MessageId::Close,
                                move || {
                                    close.reset_diagnostic_copy();
                                    close.invalidate();
                                    panel_open.set(false);
                                    current_route.set(HOME_ROUTE_ID);
                                },
                            )),
                    )
                    .child(copy_feedback_section(
                        feedback_ui,
                        CopySurface::ReconciliationReview,
                        locale,
                    ))
            },
        ))
}
