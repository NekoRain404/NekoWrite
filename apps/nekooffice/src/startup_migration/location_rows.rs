//! Shared row model and rendering for the read-only check panel and the
//! bounded creation confirmation surface.

use nekooffice_localization::{Message, MessageId};
use nsh_core::prelude::*;

use super::{BORDER, CANVAS, MUTED, TEXT};
use crate::localization::LocaleService;
use crate::selector::{static_text, text_for};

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

    pub(super) fn message_id(&self) -> MessageId {
        match self {
            Self::Checking => MessageId::DataLocationStatusChecking,
            Self::Absent => MessageId::DataLocationStatusAbsent,
            Self::PresentUnverified => MessageId::DataLocationStatusPresentUnverified,
            Self::Failed(_) => MessageId::DataLocationStatusFailed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PanelRow {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) label_message_id: Option<MessageId>,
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

fn localized_location_row(row: ReadSignal<PanelRow>, locale: LocaleService) -> impl IntoElement {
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
            text(move || {
                let row = row.get();
                match row.label_message_id {
                    Some(id) => static_text(&locale.snapshot_signal().get(), id),
                    None => row.label,
                }
            })
            .whitespace_normal()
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
            text(move || {
                let status = row.get().status;
                text_for(
                    &locale.snapshot_signal().get(),
                    Message::new(status.message_id()),
                )
            })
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

pub(super) fn location_rows_section(
    rows: Signal<Vec<PanelRow>>,
    locale: LocaleService,
) -> impl IntoElement {
    each(
        move || rows.get(),
        |row: &PanelRow| row.id.clone(),
        move |row, _| localized_location_row(row, locale),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_mapping_keeps_raw_report_labels_and_translates_only_display_words() {
        assert_eq!(RowStatus::Checking.label(), "checking");
        assert_eq!(RowStatus::Absent.label(), "absent");
        assert_eq!(RowStatus::PresentUnverified.label(), "present-unverified");
        assert_eq!(
            RowStatus::Failed("permission denied".to_owned()).label(),
            "failed"
        );
        assert_eq!(
            RowStatus::Checking.message_id(),
            MessageId::DataLocationStatusChecking
        );
        assert_eq!(
            RowStatus::Failed("permission denied".to_owned()).message_id(),
            MessageId::DataLocationStatusFailed
        );
    }
}
