//! Read-only startup data-location diagnostic panel rendering and bounded
//! creation/observation surface switching.

use nekooffice_migration::StartupPlan;
use nekooffice_migration::preflight::{
    MIGRATION_MARKER_ID, MIGRATION_MARKER_LABEL, Preflight, PreflightError, PreflightSummary,
};
use nsh_core::prelude::*;

use super::discovery::DiscoveryUi;
use super::legacy_preview_panel::legacy_preview_surface;
use super::legacy_preview_result::LegacyPreviewView;
use super::location_rows::{PanelRow, RowStatus, location_rows_section};
use super::migration_intent_panel::migration_intent_surface;
use super::migration_intent_result::{ACTION_TEXT, MigrationIntentView};
use super::reconciliation::{
    ACTION_TEXT as RECONCILIATION_ACTION_TEXT, ReconciliationView, reconciliation_surface,
};
use super::root_creation_panel::{
    confirm_surface, observation_surface, outcome_surface, running_surface,
};
use super::root_creation_result::{CreationView, ObservationView};
use super::{BORDER, MUTED, PANEL, TEXT, panel_button};
use crate::route::HOME_ROUTE_ID;

pub(super) fn summary_text(summary: PreflightSummary) -> &'static str {
    match summary {
        PreflightSummary::Indeterminate => {
            "Cannot determine migration status. Nothing was changed."
        }
        PreflightSummary::ReconciliationRequired => {
            "A migration may be unfinished. Reconcile before proceeding."
        }
        PreflightSummary::ConflictCheckRequired => {
            "Both locations exist. Verify them before any migration."
        }
        PreflightSummary::NewLocationNeedsVerification => {
            "The proposed location exists and still needs verification."
        }
        PreflightSummary::LegacyLocationNeedsMigrationReview => {
            "Review migration from the legacy location to the proposed location. Nothing will be copied now."
        }
        PreflightSummary::CheckedTargetsAbsent => {
            "None of the checked entries were found. Other data may still exist."
        }
    }
}

pub(super) fn configuration_row(plan: &StartupPlan, error: &PreflightError) -> PanelRow {
    // Keep the original configuration failure's path and message when there
    // is one; validation-only failures still name the rejected plan.
    let (path, detail) = match &plan.configuration_failure {
        Some(failure) => (failure.display_path(), failure.message()),
        None => (String::new(), error.to_string()),
    };
    PanelRow {
        id: "config".to_owned(),
        label: "Data location configuration".to_owned(),
        path,
        status: RowStatus::Failed(detail),
    }
}

pub(super) fn preflight_rows(plan: &StartupPlan, preflight: &Preflight) -> Vec<PanelRow> {
    preflight
        .targets()
        .into_iter()
        .map(|target| {
            let label = if target.id == MIGRATION_MARKER_ID {
                MIGRATION_MARKER_LABEL.to_owned()
            } else {
                plan.candidates
                    .iter()
                    .find(|candidate| candidate.id == target.id)
                    .map_or_else(
                        || target.id.to_owned(),
                        |candidate| candidate.label.to_owned(),
                    )
            };
            PanelRow {
                id: target.id.to_owned(),
                label,
                path: target.root.escaped_display(),
                status: RowStatus::Checking,
            }
        })
        .collect()
}

pub(super) fn failed_rows(rows: &[PanelRow], detail: &str) -> Vec<PanelRow> {
    rows.iter()
        .map(|row| PanelRow {
            status: RowStatus::Failed(detail.to_owned()),
            ..row.clone()
        })
        .collect()
}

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
    let legacy_preview_condition_ui = ui.clone();
    let legacy_preview_action_ui = ui.clone();
    let intent_condition_ui = ui.clone();
    let intent_action_ui = ui.clone();
    let intent_mode = ui.migration_intent_view();
    let reconciliation_condition_ui = ui.clone();
    let reconciliation_action_ui = ui.clone();
    let reconciliation_mode = ui.reconciliation_view();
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
                    move || {
                        matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && matches!(intent_mode.get(), MigrationIntentView::Idle)
                            && create_condition_ui.can_offer_create()
                    },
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
                    move || {
                        matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && matches!(intent_mode.get(), MigrationIntentView::Idle)
                            && observe_condition_ui.can_offer_observe()
                    },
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
                .child(when(
                    move || {
                        matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && matches!(intent_mode.get(), MigrationIntentView::Idle)
                            && legacy_preview_condition_ui.can_offer_legacy_preview()
                    },
                    move || {
                        let preview = legacy_preview_action_ui.clone();
                        panel_button(
                            "legacy-preview-action",
                            "Preview legacy data (read-only)",
                            move || {
                                preview.begin_legacy_preview();
                            },
                        )
                    },
                ))
                .child(when(
                    move || {
                        matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && intent_condition_ui.can_offer_migration_intent()
                    },
                    move || {
                        let intent = intent_action_ui.clone();
                        panel_button(
                            "migration-intent-action",
                            ACTION_TEXT,
                            move || {
                                intent.begin_migration_intent_confirmation();
                            },
                        )
                    },
                ))
                .child(when(
                    move || {
                        matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && reconciliation_condition_ui.can_offer_reconciliation_review()
                    },
                    move || {
                        let review = reconciliation_action_ui.clone();
                        panel_button(
                            "reconciliation-action",
                            RECONCILIATION_ACTION_TEXT,
                            move || {
                                review.begin_reconciliation_review();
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
    let preview_mode = ui.legacy_preview_view();
    let intent_mode = ui.migration_intent_view();
    let reconciliation_mode = ui.reconciliation_view();
    let reconciliation_ui = ui.clone();
    let check_ui = ui.clone();
    let confirm_ui = ui.clone();
    let running_ui = ui.clone();
    let outcome_ui = ui.clone();
    let observation_ui = ui.clone();
    let preview_ui = ui.clone();
    let intent_ui = ui;
    // Surfaces are mutually exclusive in this fixed priority order:
    // migration-intent (Confirm/Running/Outcome), legacy preview, observation,
    // creation (Confirm/Running/Outcome), then the read-only check. The
    // higher-priority surface owns the panel whenever its view is non-idle;
    // invalidation resets all modes together.
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .child(when(
            move || {
                matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && matches!(preview_mode.get(), LegacyPreviewView::Idle)
                    && matches!(observation_mode.get(), ObservationView::Idle)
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
                matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && matches!(preview_mode.get(), LegacyPreviewView::Idle)
                    && matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Confirm(_))
            },
            move || confirm_surface(confirm_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || {
                matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && matches!(preview_mode.get(), LegacyPreviewView::Idle)
                    && matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Running)
            },
            move || running_surface(running_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || {
                matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && matches!(preview_mode.get(), LegacyPreviewView::Idle)
                    && matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Outcome(_))
            },
            move || outcome_surface(outcome_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || {
                matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && matches!(preview_mode.get(), LegacyPreviewView::Idle)
                    && !matches!(observation_mode.get(), ObservationView::Idle)
            },
            move || observation_surface(observation_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || {
                matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && !matches!(preview_mode.get(), LegacyPreviewView::Idle)
            },
            move || legacy_preview_surface(preview_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || !matches!(reconciliation_mode.get(), ReconciliationView::Idle),
            move || reconciliation_surface(reconciliation_ui.clone(), panel_open, current_route),
        ))
        .child(when(
            move || {
                matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && !matches!(intent_mode.get(), MigrationIntentView::Idle)
            },
            move || migration_intent_surface(intent_ui.clone(), panel_open, current_route),
        ))
}
