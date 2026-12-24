//! Settings panel rendering: theme, color, locale, read-only system motion and
//! frozen warnings/copy. All behavior delegates to SettingsUi/services.

use nekooffice_appearance::{
    ColorSchemeChoice, Notice, Observed, SystemMotion, ThemeId, ThemeSnapshot, TokenId,
};
use nekooffice_localization::{Message, MessageId};
use nekooffice_platform::settings::SettingsField;
use nsh_base::{button, radio, radio_group};
use nsh_core::prelude::*;

use super::service::SettingsUi;
use super::status::SettingsStatusKind;
use crate::appearance::snapshot_color;
use crate::selector::{can_render_static, language_selector, static_text, text_for};

fn settings_button(
    settings: SettingsUi,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let appearance = settings.appearance().snapshot_signal();
    button()
        .test_id(test_id)
        .disabled(move || !can_render_static(&settings.locale().snapshot_signal().get(), label))
        .on_press(on_press)
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(move || snapshot_color(&appearance.get(), TokenId::Border))
        .bg(move || snapshot_color(&appearance.get(), TokenId::Panel))
        .child(
            text(move || static_text(&settings.locale().snapshot_signal().get(), label))
                .text_size(px(13.0))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
        )
}

fn choice_radio(
    ui: SettingsUi,
    choice: ColorSchemeChoice,
    label: MessageId,
    test_id: &'static str,
) -> impl IntoElement {
    let appearance = ui.appearance().snapshot_signal();
    radio()
        .test_id(test_id)
        .checked(move || appearance.get().requested.color_scheme == choice)
        .disabled(move || {
            !ui.status.get().editable()
                || !can_render_static(&ui.locale().snapshot_signal().get(), label)
        })
        .on_change(move |checked: &bool| {
            if *checked {
                ui.select(choice);
            }
        })
        .child(
            text(move || static_text(&ui.locale().snapshot_signal().get(), label))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
        )
}

fn theme_radio(ui: SettingsUi) -> impl IntoElement {
    let appearance = ui.appearance().snapshot_signal();
    radio()
        .test_id("settings-theme-builtin")
        .checked(move || appearance.get().requested.theme_id == ThemeId::builtin())
        .disabled(move || {
            !ui.status.get().editable()
                || !can_render_static(
                    &ui.locale().snapshot_signal().get(),
                    MessageId::ThemeBuiltin,
                )
        })
        .on_change(move |checked: &bool| {
            if *checked {
                ui.select_builtin_theme();
            }
        })
        .child(
            text(move || {
                static_text(
                    &ui.locale().snapshot_signal().get(),
                    MessageId::ThemeBuiltin,
                )
            })
            .text_color(move || snapshot_color(&appearance.get(), TokenId::Text)),
        )
}

fn localized_text(ui: SettingsUi, test_id: &'static str, message: Message) -> impl IntoElement {
    let appearance = ui.appearance().snapshot_signal();
    text(move || text_for(&ui.locale().snapshot_signal().get(), message.clone()))
        .text_size(px(12.0))
        .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
        .test_id(test_id)
}

fn has_notice(snapshot: &ThemeSnapshot, notice: Notice) -> bool {
    snapshot.notices.contains(&notice)
}

fn motion_value(snapshot: &ThemeSnapshot) -> MessageId {
    match snapshot.motion_source {
        Observed::Known(SystemMotion::Reduce) => MessageId::ReducedMotionOnSystem,
        Observed::Known(SystemMotion::NoPreference) => MessageId::ReducedMotionOffSystem,
        Observed::Unknown if has_notice(snapshot, Notice::MotionUnknown) => {
            MessageId::ReducedMotionUnavailable
        }
        Observed::Unknown => MessageId::ReducedMotionLoading,
    }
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

fn theme_unavailable_warning(ui: SettingsUi) -> impl IntoElement {
    let appearance = ui.appearance().snapshot_signal();
    let locale = ui.locale().snapshot_signal();
    text(move || {
        let snapshot = appearance.get();
        let message = Message::with_text(
            MessageId::ThemeUnavailableWarning,
            "id",
            snapshot.requested.theme_id.as_str().to_owned(),
        );
        text_for(&locale.get(), message)
    })
    .text_size(px(12.0))
    .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
    .test_id("settings-theme-warning")
}

pub(crate) fn settings_panel(ui: SettingsUi) -> impl IntoElement {
    let snapshot = ui.locale().snapshot_signal();
    let appearance = ui.appearance().snapshot_signal();
    view()
        .test_id("settings-panel")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(2.0))
        .bg(move || snapshot_color(&appearance.get(), TokenId::Panel))
        .child(
            text(move || static_text(&snapshot.get(), MessageId::SettingsTitle))
                .text_size(px(18.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text))
                .test_id("settings-title"),
        )
        .child(
            text(move || static_text(&snapshot.get(), MessageId::ThemeTitle))
                .text_size(px(13.0))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text))
                .test_id("settings-theme-title"),
        )
        .child(
            radio_group()
                .test_id("settings-theme-group")
                .accessibility_label(move || {
                    SharedString::from(static_text(&snapshot.get(), MessageId::ThemeTitle))
                })
                .flex_row()
                .gap(px(12.0))
                .child(theme_radio(ui)),
        )
        .child(when(
            move || has_notice(&appearance.get(), Notice::ThemeUnavailable),
            move || theme_unavailable_warning(ui),
        ))
        .child(
            text(move || static_text(&snapshot.get(), MessageId::ColorSchemeTitle))
                .text_size(px(13.0))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text))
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
            text(move || static_text(&snapshot.get(), MessageId::ReducedMotionTitle))
                .text_size(px(13.0))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Text))
                .test_id("settings-reduced-motion-title"),
        )
        .child(
            text(move || {
                let snapshot = appearance.get();
                static_text(
                    &ui.locale().snapshot_signal().get(),
                    motion_value(&snapshot),
                )
            })
            .text_size(px(13.0))
            .text_color(move || snapshot_color(&appearance.get(), TokenId::Text))
            .test_id("settings-reduced-motion-value"),
        )
        .child(when(
            move || has_notice(&appearance.get(), Notice::SystemColorUnknownKeepingLast),
            move || {
                localized_text(
                    ui,
                    "settings-system-color-warning",
                    Message::new(MessageId::SystemColorUnknownKeepingLastWarning),
                )
            },
        ))
        .child(when(
            move || {
                !has_notice(&appearance.get(), Notice::SystemColorUnknownKeepingLast)
                    && has_notice(&appearance.get(), Notice::SystemColorUnknownInitial)
            },
            move || {
                localized_text(
                    ui,
                    "settings-system-color-warning",
                    Message::new(MessageId::SystemColorUnknownInitialWarning),
                )
            },
        ))
        .child(when(
            move || has_notice(&appearance.get(), Notice::MotionUnknown),
            move || {
                localized_text(
                    ui,
                    "settings-motion-warning",
                    Message::new(MessageId::MotionUnknownWarning),
                )
            },
        ))
        .child(when(
            move || has_notice(&appearance.get(), Notice::SubscriptionUnavailable),
            move || {
                localized_text(
                    ui,
                    "settings-subscription-warning",
                    Message::new(MessageId::SubscriptionUnavailableWarning),
                )
            },
        ))
        .child(when(
            move || {
                appearance
                    .get()
                    .notices
                    .iter()
                    .any(|notice| matches!(notice, Notice::TokenFallback(_)))
            },
            move || {
                localized_text(
                    ui,
                    "settings-token-warning",
                    Message::new(MessageId::TokenFallbackWarning),
                )
            },
        ))
        .child(
            text(move || ui.status.get().label())
                .text_size(px(12.0))
                .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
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
            .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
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
            .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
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
            .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
            .test_id("settings-language-save-status"),
        )
        .child(when(
            move || {
                matches!(
                    ui.status.get(),
                    SettingsStatusKind::RootUnavailable
                        | SettingsStatusKind::Uncertain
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
                    .text_color(move || snapshot_color(&appearance.get(), TokenId::Muted))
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
