//! Clipboard copy state, guarded lifecycle and feedback rendering for the
//! read-only check and pending-migration review surfaces. No filesystem,
//! marker or worker lease is touched; the only effect is the NSH clipboard.

use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::element::{Signal, set_clipboard_text, spawn};
use nsh_core::prelude::*;

use super::diagnostic_local_state::{
    CopyStateView, copy_start_allowed, next_copy_ticket, reset_copy_state, resolve_copy_result,
    visible_feedback,
};
use super::diagnostic_report::{
    CheckReportContext, CopyError, CopyFeedback, CopySurface, capture_check_report,
    capture_review_report, format_check_report, format_review_report,
};
use super::discovery::DiscoveryUi;
use super::legacy_preview_result::LegacyPreviewView;
use super::location_rows::{PanelRow, RowStatus};
use super::migration_intent_result::MigrationIntentView;
use super::reconciliation::{ReconciliationOutcome, ReconciliationPaths, ReconciliationView};
use super::root_creation_result::{CreationView, ObservationView};
use super::{BORDER, MUTED, PANEL, TEXT};
use crate::localization::LocaleService;
use crate::selector::{static_text, text_for};

#[derive(Clone)]
pub(super) struct DiagnosticCopyState {
    pub(super) context: CheckReportContext,
    pub(super) feedback: Signal<CopyFeedback>,
    pub(super) ticket: Signal<Option<u64>>,
    pub(super) surface: Signal<Option<CopySurface>>,
}

impl DiagnosticCopyState {
    pub(super) fn new(context: CheckReportContext) -> Self {
        Self {
            context,
            feedback: signal(CopyFeedback::None),
            ticket: signal(None),
            surface: signal(None),
        }
    }

    pub(super) fn reset(&self) {
        let state = reset_copy_state();
        self.ticket.set(state.ticket);
        self.feedback.set(state.feedback);
        self.surface.set(None);
    }
}

enum CopySurfaceCapture {
    Check {
        active_ticket: Signal<Option<u64>>,
        rows: Signal<Vec<PanelRow>>,
        reconciliation_view: Signal<ReconciliationView>,
        intent_view: Signal<MigrationIntentView>,
        preview_view: Signal<LegacyPreviewView>,
        creation_view: Signal<CreationView>,
        observation_view: Signal<ObservationView>,
    },
    Review {
        view: Signal<ReconciliationView>,
        paths: ReconciliationPaths,
        outcome: ReconciliationOutcome,
    },
}

impl CopySurfaceCapture {
    fn still_current(&self) -> bool {
        match self {
            Self::Check {
                active_ticket,
                rows,
                reconciliation_view,
                intent_view,
                preview_view,
                creation_view,
                observation_view,
            } => {
                let rows = rows.get();
                active_ticket.get().is_none()
                    && !rows.is_empty()
                    && rows
                        .iter()
                        .all(|row| !matches!(row.status, RowStatus::Checking))
                    && matches!(reconciliation_view.get(), ReconciliationView::Idle)
                    && matches!(intent_view.get(), MigrationIntentView::Idle)
                    && matches!(preview_view.get(), LegacyPreviewView::Idle)
                    && matches!(creation_view.get(), CreationView::Idle)
                    && matches!(observation_view.get(), ObservationView::Idle)
            }
            Self::Review {
                view,
                paths,
                outcome,
            } => matches!(
                view.get(),
                ReconciliationView::Outcome(current_paths, current_outcome)
                    if current_paths == *paths && current_outcome == *outcome
            ),
        }
    }
}

impl DiscoveryUi {
    pub(super) fn check_completed(&self) -> bool {
        if self.active_ticket.get().is_some() {
            return false;
        }
        let rows = self.rows.get();
        !rows.is_empty()
            && rows
                .iter()
                .all(|row| !matches!(row.status, RowStatus::Checking))
    }

    pub(super) fn reset_diagnostic_copy(&self) {
        self.diagnostic_copy.reset();
    }

    pub(super) fn copy_check_report(&self) {
        self.begin_diagnostic_copy(CopySurface::Check);
    }

    pub(super) fn copy_review_report(&self) {
        self.begin_diagnostic_copy(CopySurface::ReconciliationReview);
    }

    fn show_copy_feedback(&self, surface: CopySurface, feedback: CopyFeedback) {
        self.diagnostic_copy.ticket.set(None);
        self.diagnostic_copy.surface.set(Some(surface));
        self.diagnostic_copy.feedback.set(feedback);
    }

    fn check_surface_capture(&self) -> CopySurfaceCapture {
        CopySurfaceCapture::Check {
            active_ticket: self.active_ticket,
            rows: self.rows,
            reconciliation_view: self.reconciliation.view,
            intent_view: self.migration_intent.view,
            preview_view: self.legacy_preview.view,
            creation_view: self.creation_view,
            observation_view: self.observation_view,
        }
    }

    fn begin_diagnostic_copy(&self, surface: CopySurface) {
        if !copy_start_allowed(self.diagnostic_copy.feedback.get()) {
            return;
        }
        self.reset_diagnostic_copy();
        let prepared = match surface {
            CopySurface::Check => {
                let summary = self.summary.get_untracked();
                let rows = self.rows.get_untracked();
                capture_check_report(
                    &self.diagnostic_copy.context,
                    self.check_completed(),
                    summary.report_text(),
                    &rows,
                )
                .map(|snapshot| (format_check_report(&snapshot), self.check_surface_capture()))
            }
            CopySurface::ReconciliationReview => {
                let view = self.reconciliation.view.get_untracked();
                capture_review_report(&view).map(|snapshot| {
                    let capture = match view {
                        ReconciliationView::Outcome(paths, outcome) => CopySurfaceCapture::Review {
                            view: self.reconciliation.view,
                            paths,
                            outcome,
                        },
                        ReconciliationView::Idle | ReconciliationView::Running(_) => {
                            unreachable!("captured Outcome review report")
                        }
                    };
                    (format_review_report(&snapshot), capture)
                })
            }
        };
        let (report, capture) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                self.show_copy_feedback(surface, CopyFeedback::Error(error));
                return;
            }
        };
        let Some(ticket) = next_copy_ticket(self.migration_intent.counter.get()) else {
            self.show_copy_feedback(surface, CopyFeedback::Error(CopyError::TicketExhausted));
            return;
        };
        self.migration_intent.counter.set(ticket);
        self.diagnostic_copy.surface.set(Some(surface));
        self.diagnostic_copy.ticket.set(Some(ticket));
        self.diagnostic_copy.feedback.set(CopyFeedback::Pending);
        let captured_epoch = self.epoch.get();
        let diagnostic = self.diagnostic_copy.clone();
        let current_epoch = self.epoch;
        // The clipboard answer returns to the engine thread; it may write
        // feedback only while this exact ticket/surface/epoch still match.
        self.task_owner.run(|| {
            spawn(async move {
                let write = set_clipboard_text(report).await;
                let state = CopyStateView {
                    ticket: diagnostic.ticket.get(),
                    feedback: diagnostic.feedback.get(),
                };
                let next = resolve_copy_result(
                    state,
                    ticket,
                    captured_epoch,
                    current_epoch.get(),
                    capture.still_current(),
                    write,
                );
                if next != state {
                    diagnostic.ticket.set(next.ticket);
                    diagnostic.feedback.set(next.feedback);
                    if next.ticket.is_none() && next.feedback == CopyFeedback::None {
                        diagnostic.surface.set(None);
                    }
                }
            });
        });
    }
}

pub(super) fn copy_action_button(
    ui: DiscoveryUi,
    test_id: &'static str,
    surface: CopySurface,
    locale: LocaleService,
) -> impl IntoElement {
    let feedback = ui.diagnostic_copy.feedback;
    button()
        .test_id(test_id)
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .disabled(move || !copy_start_allowed(feedback.get()))
        .accessibility_label(move || {
            Some(SharedString::from(static_text(
                &locale.snapshot_signal().get(),
                surface.message_id(),
            )))
        })
        .on_press(move || match surface {
            CopySurface::Check => ui.copy_check_report(),
            CopySurface::ReconciliationReview => ui.copy_review_report(),
        })
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || static_text(&locale.snapshot_signal().get(), surface.message_id()))
                .whitespace_normal()
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}

pub(super) fn copy_review_action_button(
    ui: DiscoveryUi,
    test_id: &'static str,
    locale: LocaleService,
) -> impl IntoElement {
    let feedback = ui.diagnostic_copy.feedback;
    button()
        .test_id(test_id)
        .flex_shrink(1.0)
        .min_w(px(0.0))
        .disabled(move || !copy_start_allowed(feedback.get()))
        .accessibility_label(move || {
            Some(SharedString::from(text_for(
                &locale.snapshot_signal().get(),
                Message::new(MessageId::ReconciliationCopyReview),
            )))
        })
        .on_press(move || ui.copy_review_report())
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || {
                text_for(
                    &locale.snapshot_signal().get(),
                    Message::new(MessageId::ReconciliationCopyReview),
                )
            })
            .whitespace_normal()
            .text_size(px(13.0))
            .text_color(TEXT),
        )
}

pub(super) fn copy_feedback_section(
    ui: DiscoveryUi,
    surface: CopySurface,
    locale: LocaleService,
) -> impl IntoElement {
    let feedback = ui.diagnostic_copy.feedback;
    let current_surface = ui.diagnostic_copy.surface;
    view()
        .flex_col()
        .gap(px(4.0))
        .child(when(
            move || {
                matches!(
                    visible_feedback(feedback.get(), current_surface.get(), surface),
                    CopyFeedback::Pending
                )
            },
            move || {
                text(move || {
                    visible_feedback(feedback.get(), current_surface.get(), surface)
                        .message_id()
                        .map_or_else(String::new, |id| {
                            static_text(&locale.snapshot_signal().get(), id)
                        })
                })
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("diagnostic-copy-pending")
            },
        ))
        .child(when(
            move || {
                matches!(
                    visible_feedback(feedback.get(), current_surface.get(), surface),
                    CopyFeedback::Status(_)
                )
            },
            move || {
                text(move || {
                    match visible_feedback(feedback.get(), current_surface.get(), surface) {
                        CopyFeedback::Status(status) => {
                            static_text(&locale.snapshot_signal().get(), status.message_id())
                        }
                        _ => String::new(),
                    }
                })
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("diagnostic-copy-status")
            },
        ))
        .child(when(
            move || {
                matches!(
                    visible_feedback(feedback.get(), current_surface.get(), surface),
                    CopyFeedback::Error(_)
                )
            },
            move || {
                text(move || {
                    match visible_feedback(feedback.get(), current_surface.get(), surface) {
                        CopyFeedback::Error(error) => {
                            static_text(&locale.snapshot_signal().get(), error.message_id())
                        }
                        _ => String::new(),
                    }
                })
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id("diagnostic-copy-error")
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_surface_message_ids_map_to_existing_ids() {
        assert_eq!(
            CopySurface::Check.message_id(),
            MessageId::DataLocationCopyReport
        );
        assert_eq!(
            CopySurface::ReconciliationReview.message_id(),
            MessageId::ReconciliationCopyReview
        );
    }
}
