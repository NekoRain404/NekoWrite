//! Bootstrap Home view for cold-start pending-open intents.

use nsh_core::prelude::*;

use super::BORDER;
use super::MUTED;
use super::PANEL;
use super::TEXT;
use super::panel_button;
use super::pending_open::{
    MAX_DISPLAY_PATH_CHARS, PendingCancelAction, PendingOpenRejection, PendingOpenState,
    bounded_display_path,
};

pub(super) fn pending_panel(pending: Signal<PendingOpenState>) -> impl IntoElement {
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
            text(move || pending.with(|state| format!("Pending opens: {}", state.count())))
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
                            pending.with(|state| {
                                format!(
                                    "Command line rejected: {} argument(s); nothing was queued.",
                                    state.rejected_total()
                                )
                            })
                        })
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
                            pending.with(|state| match state.first() {
                                Some(intent) => {
                                    format!("First request ID: {}", intent.request_id())
                                }
                                None => String::new(),
                            })
                        })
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
                        .text_size(px(12.0))
                        .text_color(MUTED)
                        .test_id("pending-open-first-path"),
                    )
                    .child(
                        text("Not opened yet — pending opens wait for a verified data root.")
                            .text_size(px(11.0))
                            .text_color(MUTED)
                            .test_id("pending-open-not-opened"),
                    )
                    .child(
                        text("Data root is not verified yet; no file has been read.")
                            .text_size(px(11.0))
                            .text_color(MUTED)
                            .test_id("pending-open-root-unverified"),
                    )
                    .child(
                        text("Pending opens are not kept after exit.")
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
                            panel_button(
                                "pending-open-cancel-first",
                                "Cancel first pending open",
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
