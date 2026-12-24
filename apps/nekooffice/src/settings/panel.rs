//! Settings panel rendering: shared Home panel slot, localized labels and
//! per-domain status. All behavior delegates to SettingsUi/LocaleService.

use nekooffice_localization::MessageId;
use nekooffice_platform::settings::{ColorSchemeChoice, SettingsField};
use nsh_base::{button, radio, radio_group};
use nsh_core::prelude::*;

use super::service::SettingsUi;
use super::status::SettingsStatusKind;
use crate::selector::{can_render_static, language_selector, static_text};
use crate::startup_migration::{BORDER, MUTED, PANEL, TEXT};

fn settings_button(
    settings: SettingsUi,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .disabled(move || !can_render_static(&settings.locale().snapshot_signal().get(), label))
        .on_press(on_press)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(text(move || {
            static_text(&settings.locale().snapshot_signal().get(), label)
        }))
}

fn choice_radio(
    ui: SettingsUi,
    choice: ColorSchemeChoice,
    label: MessageId,
    test_id: &'static str,
) -> impl IntoElement {
    radio()
        .test_id(test_id)
        .checked(move || ui.choice.get() == choice)
        .disabled(move || {
            !ui.status.get().editable()
                || !can_render_static(&ui.locale().snapshot_signal().get(), label)
        })
        .on_change(move |checked: &bool| {
            if *checked {
                ui.select(choice);
            }
        })
        .child(text(move || {
            static_text(&ui.locale().snapshot_signal().get(), label)
        }))
}

fn locale_status_known(kind: SettingsStatusKind) -> bool {
    matches!(
        kind,
        SettingsStatusKind::Saving
            | SettingsStatusKind::Saved
            | SettingsStatusKind::Failed
            | SettingsStatusKind::RootUnavailable
            | SettingsStatusKind::Corrupt
            | SettingsStatusKind::Unsupported
            | SettingsStatusKind::Unreadable
            | SettingsStatusKind::RootUnsafe
            | SettingsStatusKind::RootInvalid
    )
}

fn locale_status_message(kind: SettingsStatusKind) -> Option<MessageId> {
    match kind {
        SettingsStatusKind::Saving | SettingsStatusKind::Saved | SettingsStatusKind::Failed => {
            kind.message_id(SettingsField::Locale)
        }
        SettingsStatusKind::RootUnavailable
        | SettingsStatusKind::Corrupt
        | SettingsStatusKind::Unsupported
        | SettingsStatusKind::Unreadable
        | SettingsStatusKind::RootUnsafe
        | SettingsStatusKind::RootInvalid => Some(MessageId::ReadOnlyScope),
        _ => None,
    }
}

pub(crate) fn settings_panel(ui: SettingsUi) -> impl IntoElement {
    let snapshot = ui.locale().snapshot_signal();
    view()
        .test_id("settings-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(
            text(move || static_text(&snapshot.get(), MessageId::SettingsTitle))
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .test_id("settings-title"),
        )
        .child(
            text(move || static_text(&snapshot.get(), MessageId::ColorSchemeTitle))
                .text_size(px(13.0))
                .text_color(TEXT)
                .test_id("settings-color-scheme-title"),
        )
        .child(
            radio_group()
                .accessibility_label(move || {
                    SharedString::from(static_text(&snapshot.get(), MessageId::ColorSchemeTitle))
                })
                .flex_row()
                .gap(px(12.0))
                .child(choice_radio(
                    ui,
                    ColorSchemeChoice::System,
                    MessageId::ColorSystem,
                    "settings-color-system",
                ))
                .child(choice_radio(
                    ui,
                    ColorSchemeChoice::Light,
                    MessageId::ColorLight,
                    "settings-color-light",
                ))
                .child(choice_radio(
                    ui,
                    ColorSchemeChoice::Dark,
                    MessageId::ColorDark,
                    "settings-color-dark",
                )),
        )
        .child(language_selector(ui))
        .child(
            text(move || ui.status.get().label())
                .text_size(px(12.0))
                .text_color(MUTED)
                .test_id("settings-status-kind"),
        )
        .child(
            text(move || {
                ui.status
                    .get()
                    .message_id(SettingsField::ColorScheme)
                    .map(|id| static_text(&snapshot.get(), id))
                    .unwrap_or_default()
            })
            .text_size(px(12.0))
            .text_color(MUTED)
            .test_id("settings-save-status"),
        )
        .child(
            text(move || {
                let kind = ui.locale_status.get();
                if locale_status_known(kind) {
                    kind.label()
                } else {
                    ""
                }
            })
            .text_size(px(12.0))
            .text_color(MUTED)
            .test_id("settings-language-status-kind"),
        )
        .child(
            text(move || {
                let kind = ui.locale_status.get();
                if locale_status_known(kind) {
                    locale_status_message(kind)
                        .map(|id| static_text(&snapshot.get(), id))
                        .unwrap_or_default()
                } else {
                    String::new()
                }
            })
            .text_size(px(12.0))
            .text_color(MUTED)
            .test_id("settings-language-save-status"),
        )
        .child(when(
            move || {
                matches!(
                    ui.status.get(),
                    SettingsStatusKind::RootUnavailable
                        | SettingsStatusKind::Corrupt
                        | SettingsStatusKind::Unsupported
                        | SettingsStatusKind::Unreadable
                        | SettingsStatusKind::RootUnsafe
                        | SettingsStatusKind::RootInvalid
                )
            },
            move || {
                text(move || static_text(&snapshot.get(), MessageId::ReadOnlyScope))
                    .text_size(px(12.0))
                    .text_color(MUTED)
                    .test_id("settings-read-only-scope")
            },
        ))
        .child(when(
            move || ui.status.get() == SettingsStatusKind::Failed && ui.retry.get(),
            move || settings_button(ui, "settings-retry", MessageId::Retry, move || ui.retry()),
        ))
        .child(when(
            move || ui.locale_status.get() == SettingsStatusKind::Failed && ui.locale_retry.get(),
            move || {
                settings_button(ui, "settings-language-retry", MessageId::Retry, move || {
                    ui.retry_locale()
                })
            },
        ))
        .child(settings_button(
            ui,
            "settings-close",
            MessageId::Close,
            move || ui.close_panel(),
        ))
}
