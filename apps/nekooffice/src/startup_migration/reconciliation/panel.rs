//! Rendering for the read-only pending migration intent review panel: frozen
//! current paths, running notice and finite outcome/record fields. All actions
//! delegate to `DiscoveryUi`; no IO lives here.

use nekooffice_migration::reconciliation::RecordedIntentSummary;
use nsh_core::prelude::*;

use super::super::diagnostic_copy::{copy_action_button, copy_feedback_section};
use super::super::diagnostic_report::CopySurface;
use super::super::discovery::DiscoveryUi;
use super::super::{BORDER, MUTED, PANEL, TEXT, panel_button};
use super::result::{
    CLOSE_TEXT, CURRENT_SOURCE_LABEL_TEXT, CURRENT_TARGET_LABEL_TEXT, MARKER_LABEL_TEXT, NOTE_TEXT,
    RECHECK_TEXT, RECORD_SOURCE_LABEL_TEXT, RECORD_TARGET_LABEL_TEXT, RUNNING_MESSAGE_TEXT,
    RUNNING_NOTE_TEXT, ReconciliationView, TITLE_TEXT,
};
use crate::route::HOME_ROUTE_ID;

fn labeled_path(
    label_id: &'static str,
    label: &'static str,
    value_id: &'static str,
    state: Signal<ReconciliationView>,
    pick: impl Fn(&super::result::ReconciliationPaths) -> String + 'static,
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
        .child(
            text(move || match state.get() {
                ReconciliationView::Running(paths) => pick(&paths),
                ReconciliationView::Outcome(paths, _) => pick(&paths),
                ReconciliationView::Idle => String::new(),
            })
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

fn running_content() -> impl IntoElement {
    view()
        .test_id("reconciliation-running-panel")
        .flex_col()
        .gap(px(6.0))
        .child(
            text(RUNNING_MESSAGE_TEXT)
                .text_size(px(13.0))
                .text_color(TEXT)
                .test_id("reconciliation-running-message"),
        )
        .child(
            text(RUNNING_NOTE_TEXT)
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("reconciliation-running-note"),
        )
}

fn outcome_content(state: Signal<ReconciliationView>) -> impl IntoElement {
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
                        text(RECORD_SOURCE_LABEL_TEXT)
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
                        .text_size(px(13.0))
                        .text_color(TEXT)
                        .test_id("reconciliation-record-source"),
                    )
                    .child(
                        text(RECORD_TARGET_LABEL_TEXT)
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
                        .text_size(px(13.0))
                        .text_color(TEXT)
                        .test_id("reconciliation-record-target"),
                    )
                    .child(
                        text(move || {
                            record_field(format_state, |summary| {
                                format!("Record format: {}", summary.format())
                            })
                        })
                        .text_size(px(13.0))
                        .text_color(TEXT)
                        .test_id("reconciliation-record-format"),
                    )
                    .child(
                        text(move || {
                            record_field(confirmation_state, |summary| {
                                format!("Confirmation version: {}", summary.confirmation_version())
                            })
                        })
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
            text(TITLE_TEXT)
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("reconciliation-title"),
        )
        .child(
            text(NOTE_TEXT)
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
                        CURRENT_SOURCE_LABEL_TEXT,
                        "reconciliation-current-source",
                        source_state,
                        |paths| paths.source_display.clone(),
                    ))
                    .child(labeled_path(
                        "reconciliation-current-target-label",
                        CURRENT_TARGET_LABEL_TEXT,
                        "reconciliation-current-target",
                        target_state,
                        |paths| paths.target_display.clone(),
                    ))
                    .child(labeled_path(
                        "reconciliation-marker-label",
                        MARKER_LABEL_TEXT,
                        "reconciliation-marker-path",
                        marker_state,
                        |paths| paths.marker_display.clone(),
                    ))
                    .child(when(
                        move || matches!(running_condition.get(), ReconciliationView::Running(_)),
                        running_content,
                    ))
                    .child(when(
                        move || matches!(outcome_condition.get(), ReconciliationView::Outcome(..)),
                        move || outcome_content(outcome_state),
                    )),
            ),
        )
        .child(when(
            move || matches!(running_condition.get(), ReconciliationView::Running(_)),
            move || {
                let close = running_close_ui.clone();
                view().flex_row().gap(px(8.0)).child(panel_button(
                    "reconciliation-running-close",
                    CLOSE_TEXT,
                    move || {
                        close.reset_diagnostic_copy();
                        close.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                ))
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
                            .gap(px(8.0))
                            .child(copy_action_button(
                                copy,
                                "reconciliation-copy-report",
                                CopySurface::ReconciliationReview,
                            ))
                            .child(panel_button(
                                "reconciliation-recheck",
                                RECHECK_TEXT,
                                move || {
                                    recheck.reset_diagnostic_copy();
                                    recheck.recheck_after_reconciliation();
                                },
                            ))
                            .child(panel_button(
                                "reconciliation-close",
                                CLOSE_TEXT,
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
                    ))
            },
        ))
}
