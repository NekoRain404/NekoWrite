//! Read-only startup data-location diagnostic panel rendering, shared check
//! helpers and bounded surface switching.

use nekooffice_migration::StartupPlan;
use nekooffice_migration::preflight::{
    MIGRATION_MARKER_ID, MIGRATION_MARKER_LABEL, Preflight, PreflightError, PreflightSummary,
};
use nsh_core::prelude::*;

use super::discovery::DiscoveryUi;
use super::legacy_preview_panel::legacy_preview_surface;
use super::legacy_preview_result::LegacyPreviewView;
use super::location_panel_check::check_surface;
use super::location_rows::{PanelRow, RowStatus};
use super::migration_intent_panel::migration_intent_surface;
use super::migration_intent_result::MigrationIntentView;
use super::reconciliation::{ReconciliationView, reconciliation_surface};
use super::root_creation_panel::{
    confirm_surface, observation_surface, outcome_surface, running_surface,
};
use super::root_creation_result::{CreationView, ObservationView};
use super::verified_root_panel::{
    confirm_surface as verified_confirm_surface, outcome_surface as verified_outcome_surface,
    persistent_panel as verified_persistent_panel, running_surface as verified_running_surface,
};
use super::verified_root_result::VerifiedRootView;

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

pub(super) fn location_panel(
    ui: DiscoveryUi,
    warnings: Vec<String>,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
    locale: crate::localization::LocaleService,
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
    let verified_mode = ui.verified_root_view();
    let verified_confirm_ui = ui.clone();
    let verified_running_ui = ui.clone();
    let verified_outcome_ui = ui.clone();
    let persistent_ui = ui.clone();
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
            move || matches!(verified_mode.get(), VerifiedRootView::Confirm(_)),
            move || verified_confirm_surface(verified_confirm_ui.clone(), locale),
        ))
        .child(when(
            move || matches!(verified_mode.get(), VerifiedRootView::Running),
            move || {
                verified_running_surface(
                    verified_running_ui.clone(),
                    panel_open,
                    current_route,
                    locale,
                )
            },
        ))
        .child(when(
            move || matches!(verified_mode.get(), VerifiedRootView::Outcome(_)),
            move || {
                verified_outcome_surface(
                    verified_outcome_ui.clone(),
                    panel_open,
                    current_route,
                    locale,
                )
            },
        ))
        .child(when(
            move || {
                matches!(verified_mode.get(), VerifiedRootView::Idle)
                    && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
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
                    locale,
                )
            },
        ))
        .child(when(
            move || {
                matches!(verified_mode.get(), VerifiedRootView::Idle)
                    && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && matches!(preview_mode.get(), LegacyPreviewView::Idle)
                    && matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Confirm(_))
            },
            move || confirm_surface(confirm_ui.clone(), panel_open, current_route, locale),
        ))
        .child(when(
            move || {
                matches!(verified_mode.get(), VerifiedRootView::Idle)
                    && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && matches!(preview_mode.get(), LegacyPreviewView::Idle)
                    && matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Running)
            },
            move || running_surface(running_ui.clone(), panel_open, current_route, locale),
        ))
        .child(when(
            move || {
                matches!(verified_mode.get(), VerifiedRootView::Idle)
                    && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && matches!(preview_mode.get(), LegacyPreviewView::Idle)
                    && matches!(observation_mode.get(), ObservationView::Idle)
                    && matches!(view_mode.get(), CreationView::Outcome(_))
            },
            move || outcome_surface(outcome_ui.clone(), panel_open, current_route, locale),
        ))
        .child(when(
            move || {
                matches!(verified_mode.get(), VerifiedRootView::Idle)
                    && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && matches!(preview_mode.get(), LegacyPreviewView::Idle)
                    && !matches!(observation_mode.get(), ObservationView::Idle)
            },
            move || observation_surface(observation_ui.clone(), panel_open, current_route, locale),
        ))
        .child(when(
            move || {
                matches!(verified_mode.get(), VerifiedRootView::Idle)
                    && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && matches!(intent_mode.get(), MigrationIntentView::Idle)
                    && !matches!(preview_mode.get(), LegacyPreviewView::Idle)
            },
            move || legacy_preview_surface(preview_ui.clone(), panel_open, current_route, locale),
        ))
        .child(when(
            move || {
                matches!(verified_mode.get(), VerifiedRootView::Idle)
                    && !matches!(reconciliation_mode.get(), ReconciliationView::Idle)
            },
            move || {
                reconciliation_surface(reconciliation_ui.clone(), panel_open, current_route, locale)
            },
        ))
        .child(when(
            move || {
                matches!(verified_mode.get(), VerifiedRootView::Idle)
                    && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                    && !matches!(intent_mode.get(), MigrationIntentView::Idle)
            },
            move || migration_intent_surface(intent_ui.clone(), panel_open, current_route, locale),
        ))
        .child(verified_persistent_panel(persistent_ui, locale))
}
