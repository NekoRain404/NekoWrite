//! Bootstrap Home view for cold-start pending-open intents.

use nekooffice_localization::{Message, MessageId};
use nsh_core::prelude::*;

use super::pending_open::{
    MAX_DISPLAY_PATH_CHARS, PendingCancelAction, PendingOpenRejection, PendingOpenState,
    bounded_display_path,
};
use super::wiring::localized_panel_button;
use super::{BORDER, MUTED, PANEL, TEXT};
use crate::localization::LocaleService;
use crate::selector::text_for;

pub(super) fn pending_panel(
    pending: Signal<PendingOpenState>,
    locale: LocaleService,
) -> impl IntoElement {
    view()
        .test_id("pending-open-panel")
        .flex_col()
        .gap(px(6.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || {
                let count = pending.with(|state| state.count()).to_string();
                let snapshot = locale.snapshot_signal().get();
                text_for(
                    &snapshot,
                    Message::with_text(MessageId::StartupPendingCount, "count", count),
                )
            })
            .whitespace_normal()
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(TEXT)
            .test_id("pending-open-count"),
        )
        .child(when(
            move || pending.with(|state| state.rejected_total() > 0),
            move || {
                view()
                    .test_id("pending-open-rejections")
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        text(move || {
                            let count = pending.with(|state| state.rejected_total()).to_string();
                            let snapshot = locale.snapshot_signal().get();
                            text_for(
                                &snapshot,
                                Message::with_text(
                                    MessageId::StartupPendingRejectedCount,
                                    "count",
                                    count,
                                ),
                            )
                        })
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("pending-open-rejected-count"),
                    )
                    .child(each(
                        move || pending.with(|state| state.rejections().to_vec()),
                        move |rejection: &PendingOpenRejection| rejection.position(),
                        move |rejection, _| {
                            text(move || {
                                let rejection = rejection.get();
                                format!(
                                    "Argument {}: {}",
                                    rejection.position(),
                                    rejection.kind().message()
                                )
                            })
                            .whitespace_normal()
                            .text_size(px(11.0))
                            .text_color(MUTED)
                            .test_id("pending-open-rejection")
                        },
                    ))
            },
        ))
        .child(when(
            move || pending.with(|state| state.count() > 0),
            move || {
                view()
                    .test_id("pending-open-first")
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        text(move || {
                            let first = pending.with(|state| {
                                state.first().map(|intent| intent.request_id().to_string())
                            });
                            let snapshot = locale.snapshot_signal().get();
                            first
                                .map(|id| {
                                    text_for(
                                        &snapshot,
                                        Message::with_text(
                                            MessageId::StartupPendingFirstId,
                                            "id",
                                            id,
                                        ),
                                    )
                                })
                                .unwrap_or_default()
                        })
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("pending-open-first-id"),
                    )
                    .child(
                        text(move || {
                            pending.with(|state| match state.first() {
                                Some(intent) => {
                                    bounded_display_path(intent.path(), MAX_DISPLAY_PATH_CHARS)
                                }
                                None => String::new(),
                            })
                        })
                        .whitespace_normal()
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("pending-open-first-path"),
                    )
                    .child(
                        text(move || {
                            text_for(
                                &locale.snapshot_signal().get(),
                                Message::new(MessageId::StartupPendingNotOpened),
                            )
                        })
                        .whitespace_normal()
                        .text_size(px(11.0))
                        .text_color(MUTED)
                        .test_id("pending-open-not-opened"),
                    )
                    .child(
                        text(move || {
                            text_for(
                                &locale.snapshot_signal().get(),
                                Message::new(MessageId::StartupPendingRootUnverified),
                            )
                        })
                        .whitespace_normal()
                        .text_size(px(11.0))
                        .text_color(MUTED)
                        .test_id("pending-open-root-unverified"),
                    )
                    .child(
                        text(move || {
                            text_for(
                                &locale.snapshot_signal().get(),
                                Message::new(MessageId::StartupPendingNotKept),
                            )
                        })
                        .whitespace_normal()
                        .text_size(px(11.0))
                        .text_color(MUTED)
                        .test_id("pending-open-not-kept"),
                    )
                    .child(each(
                        move || {
                            pending.with(|state| {
                                PendingCancelAction::for_first(state)
                                    .into_iter()
                                    .collect::<Vec<_>>()
                            })
                        },
                        move |action: &PendingCancelAction| action.request_id(),
                        move |action, _| {
                            // Capture the rendered action (bound to its
                            // request ID), not the current first item:
                            // replaying it later must not remove a different
                            // request.
                            let rendered = action.get_untracked();
                            localized_panel_button(
                                locale,
                                "pending-open-cancel-first",
                                MessageId::StartupPendingCancelFirst,
                                move || {
                                    pending.update(|state| {
                                        rendered.apply(state);
                                    });
                                },
                            )
                        },
                    ))
            },
        ))
}
