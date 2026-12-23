//! Shared row model and rendering for the read-only check panel and the
//! bounded creation confirmation surface.

use nsh_core::prelude::*;

use super::{BORDER, CANVAS, MUTED, TEXT};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RowStatus {
    Checking,
    Absent,
    PresentUnverified,
    Failed(String),
}

impl RowStatus {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Checking => "checking",
            Self::Absent => "absent",
            Self::PresentUnverified => "present-unverified",
            Self::Failed(_) => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PanelRow {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) path: String,
    pub(super) status: RowStatus,
}

pub(super) fn location_row(row: ReadSignal<PanelRow>) -> impl IntoElement {
    let static_row = row.get_untracked();
    let test_id = if static_row.id == "config" {
        "data-location-config-failed".to_owned()
    } else {
        format!("data-location-row-{}", static_row.id)
    };
    let status_id = format!("data-location-status-{}", static_row.id);
    let path_id = format!("data-location-path-{}", static_row.id);
    let detail_id = format!("data-location-detail-{}", static_row.id);
    view()
        .test_id(&test_id)
        .flex_col()
        .gap(px(4.0))
        .p(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(CANVAS)
        .child(
            text(move || row.get().label.clone())
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT),
        )
        .child(
            text(move || row.get().path.clone())
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id(&path_id),
        )
        .child(
            text(move || row.get().status.label())
                .text_size(px(12.0))
                .text_color(TEXT)
                .test_id(&status_id),
        )
        .child(
            text(move || match row.get().status {
                RowStatus::Failed(ref detail) => detail.clone(),
                _ => String::new(),
            })
            .text_size(px(11.0))
            .text_color(MUTED)
            .test_id(&detail_id),
        )
}

pub(super) fn location_rows_from(rows: impl Fn() -> Vec<PanelRow> + 'static) -> impl IntoElement {
    each(
        rows,
        |row: &PanelRow| row.id.clone(),
        |row, _| location_row(row),
    )
}

pub(super) fn location_rows_section(rows: Signal<Vec<PanelRow>>) -> impl IntoElement {
    location_rows_from(move || rows.get())
}
