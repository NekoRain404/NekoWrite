//! Settings panel rendering: shared Home panel slot, exact selector/copy and
//! radio editability matrix. All behavior delegates to SettingsUi.

use nekooffice_platform::settings::ColorSchemeChoice;
use nsh_base::{button, radio, radio_group};
use nsh_core::prelude::*;

use super::service::SettingsUi;
use super::status::SettingsStatusKind;
use crate::startup_migration::{BORDER, MUTED, PANEL, TEXT};

fn settings_button(
    test_id: &'static str,
    label: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(on_press)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(text(label).text_size(px(13.0)).text_color(TEXT))
}

fn choice_radio(
    ui: SettingsUi,
    choice: ColorSchemeChoice,
    label: &'static str,
    test_id: &'static str,
) -> impl IntoElement {
    radio()
        .test_id(test_id)
        .checked(move || ui.choice.get() == choice)
        .disabled(move || !ui.status.get().editable())
        .on_change(move |checked: &bool| {
            if *checked {
                ui.select(choice);
            }
        })
        .child(text(label))
}

pub(crate) fn settings_panel(ui: SettingsUi) -> impl IntoElement {
    view()
        .test_id("settings-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(
            text("Settings")
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("settings-title"),
        )
        .child(
            text("Color scheme")
                .text_size(px(13.0))
                .text_color(TEXT)
                .test_id("settings-color-scheme-title"),
        )
        .child(
            radio_group()
                .accessibility_label("Color scheme")
                .flex_row()
                .gap(px(12.0))
                .child(choice_radio(
                    ui,
                    ColorSchemeChoice::System,
                    "System",
                    "settings-color-system",
                ))
                .child(choice_radio(
                    ui,
                    ColorSchemeChoice::Light,
                    "Light",
                    "settings-color-light",
                ))
                .child(choice_radio(
                    ui,
                    ColorSchemeChoice::Dark,
                    "Dark",
                    "settings-color-dark",
                )),
        )
        .child(
            text(move || ui.status.get().label())
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("settings-status-kind"),
        )
        .child(
            text(move || ui.status.get().copy())
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("settings-save-status"),
        )
        .child(when(
            move || ui.status.get() == SettingsStatusKind::Failed && ui.retry.get(),
            move || settings_button("settings-retry", "Retry saving", move || ui.retry()),
        ))
        .child(settings_button("settings-close", "Close", move || {
            ui.close_panel()
        }))
}
