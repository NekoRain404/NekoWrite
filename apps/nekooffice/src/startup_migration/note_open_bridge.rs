//! Behavior-preserving page panel extracted from `startup_migration.rs` to
//! keep the shared root constructor near its line budget while note-open
//! panel invalidation wiring lands.

use crate::app::BootstrapPage;
use nsh_core::prelude::*;

use super::{BORDER, MUTED, PANEL, TEXT};

pub(crate) fn page_panel(page: ReadSignal<BootstrapPage>) -> impl IntoElement {
    let test_id = page.get_untracked().test_id;
    let body = when(
        move || page.get().error.is_some(),
        move || {
            view().child(
                text(move || page.get().error.clone().unwrap_or_default())
                    .text_size(px(13.0))
                    .text_color(TEXT)
                    .test_id("page-error-message"),
            )
        },
    )
    .otherwise(move || {
        view().child(
            text(move || page.get().body.clone())
                .text_size(px(13.0))
                .text_color(MUTED)
                .test_id("page-body"),
        )
    });
    view()
        .test_id(&test_id)
        .flex_col()
        .gap(px(8.0))
        .p(px(16.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || page.get().title.clone())
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("page-title"),
        )
        .child(body)
}
