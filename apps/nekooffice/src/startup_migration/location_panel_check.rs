//! Read-only check surface rendering: rows, warnings, bounded creation,
//! observation, preview, migration-intent, reconciliation and diagnostic copy
//! actions with guarded clipboard feedback. All actions delegate to
//! `DiscoveryUi`; no IO lives here.

use nekooffice_localization::MessageId;
use nekooffice_migration::RootUseMode;
use nsh_core::prelude::*;

use super::diagnostic_copy::{copy_action_button, copy_feedback_section};
use super::diagnostic_report::CopySurface;
use super::discovery::DiscoveryUi;
use super::location_rows::location_rows_section;
use super::migration_intent_result::MigrationIntentView;
use super::reconciliation::ReconciliationView;
use super::verified_root_result::VerifiedRootView;
use super::wiring::localized_panel_button;
use super::{BORDER, MUTED, PANEL, TEXT};
use crate::localization::LocaleService;
use crate::route::HOME_ROUTE_ID;
use crate::selector::static_text;

pub(super) fn check_surface(
    ui: DiscoveryUi,
    warnings: Vec<String>,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
    locale: LocaleService,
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
    let copy_condition_ui = ui.clone();
    let copy_action_ui = ui.clone();
    let copy_feedback_ui = ui.clone();
    let verified_mode = ui.verified_root_view();
    let verified_create_condition_ui = ui.clone();
    let verified_verify_condition_ui = ui.clone();
    let verified_create_action_ui = ui.clone();
    let verified_verify_action_ui = ui.clone();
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
            text(move || {
                static_text(
                    &locale.snapshot_signal().get(),
                    MessageId::HomeCheckDataLocations,
                )
            })
            .text_size(px(18.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(TEXT)
            .test_id("data-location-panel-title"),
        )
        .child(
            text(move || {
                static_text(
                    &locale.snapshot_signal().get(),
                    MessageId::DataLocationCheckNote,
                )
            })
            .text_size(px(12.0))
            .text_color(MUTED)
            .test_id("data-location-panel-note"),
        )
        .child(
            text(move || static_text(&locale.snapshot_signal().get(), summary.get().message_id()))
                .whitespace_normal()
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
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(location_rows_section(move || rows.get(), locale)),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(when(
                    move || {
                        matches!(verified_mode.get(), VerifiedRootView::Idle)
                            && verified_create_condition_ui.can_offer_verified_create()
                    },
                    move || {
                        let create = verified_create_action_ui.clone();
                        localized_panel_button(
                            locale,
                            "create-verified-root",
                            MessageId::VerifiedCreateEntry,
                            move || {
                                create.reset_diagnostic_copy();
                                create.begin_verified_root_confirmation(RootUseMode::CreateFresh);
                            },
                        )
                    },
                ))
                .child(when(
                    move || {
                        matches!(verified_mode.get(), VerifiedRootView::Idle)
                            && verified_verify_condition_ui.can_offer_verified_verify()
                    },
                    move || {
                        let verify = verified_verify_action_ui.clone();
                        localized_panel_button(
                            locale,
                            "verify-verified-root",
                            MessageId::VerifiedVerifyEntry,
                            move || {
                                verify.reset_diagnostic_copy();
                                verify
                                    .begin_verified_root_confirmation(RootUseMode::VerifyExisting);
                            },
                        )
                    },
                ))
                .child(when(
                    move || {
                        matches!(verified_mode.get(), VerifiedRootView::Idle)
                            && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && matches!(intent_mode.get(), MigrationIntentView::Idle)
                            && create_condition_ui.can_offer_create()
                    },
                    move || {
                        let create = create_action_ui.clone();
                        localized_panel_button(
                            locale,
                            "create-empty-root",
                            MessageId::StartupCreateEmptyEntry,
                            move || {
                                create.reset_diagnostic_copy();
                                create.begin_confirmation();
                            },
                        )
                    },
                ))
                .child(when(
                    move || {
                        matches!(verified_mode.get(), VerifiedRootView::Idle)
                            && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && matches!(intent_mode.get(), MigrationIntentView::Idle)
                            && observe_condition_ui.can_offer_observe()
                    },
                    move || {
                        let observe = observe_action_ui.clone();
                        localized_panel_button(
                            locale,
                            "observe-existing-root",
                            MessageId::StartupObserveExistingEntry,
                            move || {
                                observe.reset_diagnostic_copy();
                                observe.begin_observation();
                            },
                        )
                    },
                ))
                .child(when(
                    move || {
                        matches!(verified_mode.get(), VerifiedRootView::Idle)
                            && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && matches!(intent_mode.get(), MigrationIntentView::Idle)
                            && legacy_preview_condition_ui.can_offer_legacy_preview()
                    },
                    move || {
                        let preview = legacy_preview_action_ui.clone();
                        localized_panel_button(
                            locale,
                            "legacy-preview-action",
                            MessageId::DataLocationPreviewLegacy,
                            move || {
                                preview.reset_diagnostic_copy();
                                preview.begin_legacy_preview();
                            },
                        )
                    },
                ))
                .child(when(
                    move || {
                        matches!(verified_mode.get(), VerifiedRootView::Idle)
                            && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && intent_condition_ui.can_offer_migration_intent()
                    },
                    move || {
                        let intent = intent_action_ui.clone();
                        localized_panel_button(
                            locale,
                            "migration-intent-action",
                            MessageId::MigrationIntentAction,
                            move || {
                                intent.reset_diagnostic_copy();
                                intent.begin_migration_intent_confirmation();
                            },
                        )
                    },
                ))
                .child(when(
                    move || {
                        matches!(verified_mode.get(), VerifiedRootView::Idle)
                            && matches!(reconciliation_mode.get(), ReconciliationView::Idle)
                            && reconciliation_condition_ui.can_offer_reconciliation_review()
                    },
                    move || {
                        let review = reconciliation_action_ui.clone();
                        localized_panel_button(
                            locale,
                            "reconciliation-action",
                            MessageId::DataLocationReviewIntent,
                            move || {
                                review.reset_diagnostic_copy();
                                review.begin_reconciliation_review();
                            },
                        )
                    },
                ))
                .child(when(
                    move || copy_condition_ui.check_completed(),
                    move || {
                        let copy_ui = copy_action_ui.clone();
                        copy_action_button(
                            copy_ui,
                            "data-location-copy-report",
                            CopySurface::Check,
                            locale,
                        )
                    },
                ))
                .child(localized_panel_button(
                    locale,
                    "data-location-retry",
                    MessageId::DataLocationRetry,
                    move || {
                        retry_ui.reset_diagnostic_copy();
                        retry_ui.retry();
                    },
                ))
                .child(localized_panel_button(
                    locale,
                    "data-location-close",
                    MessageId::Close,
                    move || {
                        close_ui.reset_diagnostic_copy();
                        close_ui.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                ))
                .child(localized_panel_button(
                    locale,
                    "data-location-cancel",
                    MessageId::DataLocationCancel,
                    move || {
                        cancel_ui.reset_diagnostic_copy();
                        cancel_ui.invalidate();
                        panel_open.set(false);
                        current_route.set(HOME_ROUTE_ID);
                    },
                )),
        )
        .child(copy_feedback_section(
            copy_feedback_ui,
            CopySurface::Check,
            locale,
        ))
}
