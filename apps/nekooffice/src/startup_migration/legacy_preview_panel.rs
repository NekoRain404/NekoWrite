//! Rendering for the read-only legacy folder preview surface. Every action
//! delegates to `DiscoveryUi` lifecycle methods; no IO lives here.

use nekooffice_localization::{Message, MessageId};
use nsh_core::prelude::*;

use super::discovery::DiscoveryUi;
use super::legacy_preview_locale::{LegacyPreviewEntryRow, LegacyPreviewSummaryModel};
use super::legacy_preview_result::{LegacyPreviewResult, LegacyPreviewView};
use super::wiring::{localized_panel_button, localized_panel_button_enabled_on_missing};
use super::{BORDER, MUTED, PANEL, TEXT};
use crate::localization::LocaleService;
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;

fn render_message(locale: LocaleService, message: Message) -> String {
    text_for(&locale.snapshot_signal().get(), message)
}

fn message_text(locale: LocaleService, id: MessageId) -> String {
    render_message(locale, Message::new(id))
}

fn surface_text(test_id: &'static str, text_fn: impl Fn() -> String + 'static) -> impl IntoElement {
    text(text_fn)
        .whitespace_normal()
        .text_size(px(13.0))
        .text_color(TEXT)
        .test_id(test_id)
}

fn summary_model_of(view: &LegacyPreviewView) -> Option<LegacyPreviewSummaryModel> {
    let LegacyPreviewView::Outcome(outcome) = view else {
        return None;
    };
    match &outcome.result {
        LegacyPreviewResult::Summary(model) => Some(model.clone()),
        LegacyPreviewResult::Error(_) => None,
    }
}

fn error_text_of(view: &LegacyPreviewView) -> Option<String> {
    let LegacyPreviewView::Outcome(outcome) = view else {
        return None;
    };
    match &outcome.result {
        LegacyPreviewResult::Error(message) => Some(message.clone()),
        LegacyPreviewResult::Summary(_) => None,
    }
}

fn entry_row(row: ReadSignal<LegacyPreviewEntryRow>, locale: LocaleService) -> impl IntoElement {
    let index = row.get_untracked().index;
    let row_id = format!("legacy-preview-entry-{index}");
    let name_id = format!("legacy-preview-entry-name-{index}");
    let type_id = format!("legacy-preview-entry-type-{index}");
    let size_id = format!("legacy-preview-entry-size-{index}");
    view()
        .test_id(&row_id)
        .flex_col()
        .gap(px(2.0))
        .child(
            text(move || row.get().name.clone())
                .text_size(px(13.0))
                .text_color(TEXT)
                .test_id(&name_id),
        )
        .child(
            text(move || render_message(locale, row.get().kind_message()))
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id(&type_id),
        )
        .child(
            text(move || render_message(locale, row.get().size_message()))
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id(&size_id),
        )
}

fn summary_content(state: Signal<LegacyPreviewView>, locale: LocaleService) -> impl IntoElement {
    let count_view = state;
    let types_view = state;
    let size_view = state;
    let empty_view = state;
    let truncated_view = state;
    let symlink_view = state;
    let special_view = state;
    let entries_view = state;
    let entries_empty_view = state;
    view()
        .flex_col()
        .gap(px(8.0))
        .child(
            text(move || {
                summary_model_of(&count_view.get())
                    .map(|model| render_message(locale, model.count_message()))
                    .unwrap_or_default()
            })
            .whitespace_normal()
            .text_size(px(13.0))
            .text_color(TEXT)
            .test_id("legacy-preview-count"),
        )
        .child(
            text(move || {
                summary_model_of(&types_view.get())
                    .map(|model| render_message(locale, model.types_message()))
                    .unwrap_or_default()
            })
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT)
            .test_id("legacy-preview-types"),
        )
        .child(
            text(move || {
                let Some(model) = summary_model_of(&size_view.get()) else {
                    return String::new();
                };
                render_message(locale, model.size_message())
            })
            .whitespace_normal()
            .text_size(px(12.0))
            .text_color(TEXT)
            .test_id("legacy-preview-size"),
        )
        .child(when(
            move || summary_model_of(&empty_view.get()).is_some_and(|model| model.show_empty),
            move || {
                surface_text("legacy-preview-empty", move || {
                    message_text(locale, MessageId::LegacyPreviewEmpty)
                })
            },
        ))
        .child(when(
            move || {
                summary_model_of(&truncated_view.get()).is_some_and(|model| model.show_truncated)
            },
            move || {
                surface_text("legacy-preview-truncated", move || {
                    message_text(locale, MessageId::LegacyPreviewTruncated)
                })
            },
        ))
        .child(when(
            move || {
                summary_model_of(&symlink_view.get()).is_some_and(|model| model.show_symlink_note)
            },
            move || {
                surface_text("legacy-preview-symlink-note", move || {
                    message_text(locale, MessageId::LegacyPreviewSymlinkNote)
                })
            },
        ))
        .child(when(
            move || {
                summary_model_of(&special_view.get()).is_some_and(|model| model.show_special_note)
            },
            move || {
                surface_text("legacy-preview-special-note", move || {
                    message_text(locale, MessageId::LegacyPreviewSpecialNote)
                })
            },
        ))
        .child(
            view()
                .test_id("legacy-preview-entries")
                .flex_col()
                .gap(px(6.0))
                .child(each(
                    move || {
                        summary_model_of(&entries_view.get())
                            .map(|model| model.entries)
                            .unwrap_or_default()
                    },
                    |row: &LegacyPreviewEntryRow| row.key.clone(),
                    move |row, _| entry_row(row, locale),
                ))
                .child(when(
                    move || {
                        summary_model_of(&entries_empty_view.get())
                            .is_some_and(|model| model.entries.is_empty())
                    },
                    move || text("").test_id("legacy-preview-entries-empty"),
                )),
        )
}

pub(super) fn legacy_preview_surface(
    ui: DiscoveryUi,
    panel_open: Signal<bool>,
    current_route: Signal<&'static str>,
    locale: LocaleService,
) -> impl IntoElement {
    let view_signal = ui.legacy_preview_view();
    let root_view = view_signal;
    let running_view = view_signal;
    let outcome_view = view_signal;
    let footer_view = view_signal;
    let retry_check_ui = ui.clone();
    let retry_action_ui = ui.clone();
    let cancel_ui = ui.clone();
    let close_ui = ui.clone();
    let running_close_ui = ui;
    view()
        .test_id("legacy-preview-panel")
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
            text(move || message_text(locale, MessageId::LegacyPreviewTitle))
                .whitespace_normal()
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("legacy-preview-title"),
        )
        .child(
            text(move || message_text(locale, MessageId::LegacyPreviewNote))
                .whitespace_normal()
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("legacy-preview-note"),
        )
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        text(move || {
                            message_text(locale, MessageId::StartupLegacyFolderUnverified)
                        })
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("legacy-preview-root-label"),
                    )
                    .child(
                        text(move || root_view.get().root_display())
                            .whitespace_normal()
                            .text_size(px(12.0))
                            .text_color(TEXT)
                            .test_id("legacy-preview-root"),
                    )
                    .child(
                        text(move || message_text(locale, MessageId::LegacyPreviewBoundary))
                            .whitespace_normal()
                            .text_size(px(12.0))
                            .text_color(MUTED)
                            .test_id("legacy-preview-boundary"),
                    )
                    .child(when(
                        move || matches!(running_view.get(), LegacyPreviewView::Running { .. }),
                        move || {
                            view()
                                .flex_col()
                                .gap(px(8.0))
                                .child(surface_text("legacy-preview-running-message", move || {
                                    message_text(locale, MessageId::LegacyPreviewRunningMessage)
                                }))
                                .child(surface_text("legacy-preview-running-note", move || {
                                    message_text(locale, MessageId::StartupRunningNoteRead)
                                }))
                        },
                    ))
                    .child(when(
                        move || matches!(outcome_view.get(), LegacyPreviewView::Outcome(_)),
                        move || {
                            view()
                                .flex_col()
                                .gap(px(8.0))
                                .child(when(
                                    move || error_text_of(&view_signal.get()).is_some(),
                                    move || {
                                        surface_text("legacy-preview-error", move || {
                                            error_text_of(&view_signal.get()).unwrap_or_default()
                                        })
                                    },
                                ))
                                .child(when(
                                    move || summary_model_of(&view_signal.get()).is_some(),
                                    move || summary_content(view_signal, locale),
                                ))
                        },
                    )),
            ),
        )
        .child(when(
            move || matches!(footer_view.get(), LegacyPreviewView::Running { .. }),
            move || {
                let close = running_close_ui.clone();
                view().flex_row().flex_wrap().gap(px(8.0)).child(
                    localized_panel_button_enabled_on_missing(
                        locale,
                        "legacy-preview-close",
                        MessageId::Close,
                        move || {
                            close.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        },
                    ),
                )
            },
        ))
        .child(when(
            move || matches!(footer_view.get(), LegacyPreviewView::Outcome(_)),
            move || {
                let retry_check = retry_check_ui.clone();
                let retry_action = retry_action_ui.clone();
                let cancel = cancel_ui.clone();
                let close = close_ui.clone();
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(when(
                        move || retry_check.legacy_preview_retry_available(),
                        move || {
                            let action = retry_action.clone();
                            localized_panel_button(
                                locale,
                                "legacy-preview-retry",
                                MessageId::DataLocationRetry,
                                move || {
                                    action.retry_legacy_preview();
                                },
                            )
                        },
                    ))
                    .child(localized_panel_button(
                        locale,
                        "legacy-preview-cancel",
                        MessageId::DataLocationCancel,
                        move || {
                            cancel.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        },
                    ))
                    .child(localized_panel_button_enabled_on_missing(
                        locale,
                        "legacy-preview-close",
                        MessageId::Close,
                        move || {
                            close.invalidate();
                            panel_open.set(false);
                            current_route.set(HOME_ROUTE_ID);
                        },
                    ))
            },
        ))
}
