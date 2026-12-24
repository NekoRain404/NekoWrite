//! Static font preference panel. It renders selectors and honest preview-only
//! statuses; it never writes document styles or calls register_font.

mod controls;
mod source;
mod status;

use nekooffice_appearance::TokenId;
use nekooffice_fonts::FontSource;
use nekooffice_localization::MessageId;
use nsh_base::button;
use nsh_core::LiveRegion;
use nsh_core::prelude::*;

use super::service::SettingsUi;
use super::status::SettingsStatusKind;
use crate::appearance::snapshot_color;
use controls::{ROLES, RoleRow, family_control, localized};
use source::source_controls;
use status::{preview, role_applied, status_message, warning_text};

fn font_button(
    ui: SettingsUi,
    test_id: &'static str,
    label: MessageId,
    disabled: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let appearance = ui.appearance().snapshot_signal();
    let snapshot = ui.font().snapshot_signal();
    button()
        .test_id(test_id)
        .disabled(move || {
            let _ = snapshot.get();
            disabled
                || !ui.status.get().editable()
                || (ui.font().preference().source != FontSource::System
                    && label == MessageId::FontRefresh)
                || !ui
                    .locale()
                    .snapshot_signal()
                    .get()
                    .render(&nekooffice_localization::Message::new(label))
                    .is_ok()
        })
        .on_press(on_press)
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(move || snapshot_color(&appearance.get(), TokenId::Border))
        .bg(move || snapshot_color(&appearance.get(), TokenId::Panel))
        .child(
            text(move || {
                let _ = snapshot.get();
                localized(ui, label)
            })
            .text_size(px(12.0))
            .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
        )
}

pub(crate) fn font_panel(ui: SettingsUi) -> impl IntoElement {
    let snapshot = ui.font().snapshot_signal();
    let appearance = ui.appearance().snapshot_signal();
    view()
        .flex_col()
        .gap(px(4.0))
        .test_id("settings-fonts")
        .child(
            text(move || localized(ui, MessageId::FontsTitle))
                .test_id("settings-font-title")
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
        )
        .child(
            text(move || localized(ui, MessageId::FontPreviewOnly))
                .test_id("settings-font-preview-only")
                .text_size(px(11.0))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted)),
        )
        .child(source_controls(ui))
        .children(ROLES.into_iter().map(|row: RoleRow| {
            view()
                .flex_col()
                .gap(px(2.0))
                .child(family_control(
                    ui,
                    row,
                    match row.role {
                        nekooffice_fonts::FontRole::Ui => "settings-font-ui-family-default",
                        nekooffice_fonts::FontRole::SourceView => {
                            "settings-font-src-family-default"
                        }
                        nekooffice_fonts::FontRole::EditorView => {
                            "settings-font-view-family-default"
                        }
                    },
                ))
                .child(role_applied(ui, row))
                .child(preview(ui, row))
        }))
        .child(
            text(move || warning_text(ui, &snapshot.get()))
                .test_id("settings-font-warning")
                .text_size(px(11.0))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted)),
        )
        .child(
            text(move || status_message(ui, &snapshot.get()).unwrap_or_default())
                .test_id("settings-font-status")
                .accessibility_live_region(move || LiveRegion::Polite)
                .text_size(px(11.0))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted)),
        )
        .child(font_button(
            ui,
            "settings-font-refresh",
            MessageId::FontRefresh,
            false,
            move || ui.refresh_fonts(),
        ))
        .child(when(
            move || ui.font_status.get() == SettingsStatusKind::Failed && ui.font_retry.get(),
            move || {
                font_button(
                    ui,
                    "settings-font-retry",
                    MessageId::FontRetry,
                    false,
                    move || ui.retry_fonts(),
                )
            },
        ))
}
