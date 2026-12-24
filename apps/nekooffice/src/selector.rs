//! Language radio selector and small localized text helpers. Rendering stays
//! in the UI layer; all policy is delegated to localization/settings services.

use nekooffice_localization::{
    Diagnostic, LanguageTag, LocalePreference, Message, MessageId, RenderError,
};
use nsh_base::{button, radio, radio_group};
use nsh_core::prelude::*;

use crate::settings::SettingsUi;
use crate::snapshot::LocaleSnapshot;
use crate::startup_migration::{BORDER, MUTED, PANEL, SELECTED, TEXT};

pub(crate) fn text_for(snapshot: &LocaleSnapshot, message: Message) -> String {
    snapshot
        .render(&message)
        .unwrap_or_else(|error| match error {
            RenderError::MissingCritical(_) | RenderError::Arguments(_) => {
                "[unavailable]".to_owned()
            }
        })
}

pub(crate) fn static_text(snapshot: &LocaleSnapshot, id: MessageId) -> String {
    text_for(snapshot, Message::new(id))
}

pub(crate) fn can_render_static(snapshot: &LocaleSnapshot, id: MessageId) -> bool {
    snapshot.render(&Message::new(id)).is_ok()
}

fn option(
    settings: SettingsUi,
    preference: LocalePreference,
    label: MessageId,
    test_id: &'static str,
) -> impl IntoElement {
    let selected = preference.clone();
    let chosen = preference;
    radio()
        .test_id(test_id)
        .px(px(4.0))
        .py(px(2.0))
        .rounded(px(6.0))
        .focus_visible(|style| style.bg(SELECTED))
        .checked(move || settings.locale().snapshot_signal().get().preference() == &selected)
        .disabled(move || {
            !settings.status.get().editable()
                || !can_render_static(&settings.locale().snapshot_signal().get(), label)
        })
        .on_change(move |checked: &bool| {
            if *checked {
                settings.select_locale(chosen.clone());
            }
        })
        .child(text(move || {
            static_text(&settings.locale().snapshot_signal().get(), label)
        }))
}

fn explicit_label(snapshot: &LocaleSnapshot, tag: &LanguageTag) -> Message {
    let message_id = if snapshot
        .diagnostics()
        .iter()
        .any(|diagnostic| matches!(diagnostic, Diagnostic::UnsupportedLocale { .. }))
    {
        MessageId::LanguageUnknownOption
    } else {
        MessageId::LanguageOtherOption
    };
    Message::with_text(message_id, "tag", tag.as_str().to_owned())
}

fn explicit_option(settings: SettingsUi, tag: LanguageTag) -> impl IntoElement {
    let selected = LocalePreference::Explicit(tag.clone());
    let chosen = LocalePreference::Explicit(tag.clone());
    let tag_for_label = tag.clone();
    radio()
        .test_id("settings-language-other")
        .px(px(4.0))
        .py(px(2.0))
        .rounded(px(6.0))
        .focus_visible(|style| style.bg(SELECTED))
        .checked(move || settings.locale().snapshot_signal().get().preference() == &selected)
        .disabled(move || {
            let snapshot = settings.locale().snapshot_signal().get();
            !settings.status.get().editable()
                || snapshot.render(&explicit_label(&snapshot, &tag)).is_err()
        })
        .on_change(move |checked: &bool| {
            if *checked {
                settings.select_locale(chosen.clone());
            }
        })
        .child(text(move || {
            let snapshot = settings.locale().snapshot_signal().get();
            text_for(&snapshot, explicit_label(&snapshot, &tag_for_label))
        }))
}

fn refresh_button(settings: SettingsUi) -> impl IntoElement {
    button()
        .test_id("settings-language-refresh")
        .disabled(move || {
            !can_render_static(
                &settings.locale().snapshot_signal().get(),
                MessageId::LanguageRefresh,
            )
        })
        .on_press(move || settings.refresh_language())
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(text(move || {
            static_text(
                &settings.locale().snapshot_signal().get(),
                MessageId::LanguageRefresh,
            )
        }))
}

pub(crate) fn language_selector(settings: SettingsUi) -> impl IntoElement {
    let snapshot = settings.locale().snapshot_signal();
    view()
        .flex_col()
        .gap(px(8.0))
        .child(
            text(move || static_text(&snapshot.get(), MessageId::LanguageTitle))
                .text_size(px(13.0))
                .text_color(TEXT)
                .test_id("settings-language-title"),
        )
        .child(
            radio_group()
                .test_id("settings-language")
                .axis(nsh_core::geometry::Axis::Horizontal)
                .accessibility_label(move || {
                    SharedString::from(static_text(&snapshot.get(), MessageId::LanguageTitle))
                })
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(option(
                    settings,
                    LocalePreference::System,
                    MessageId::LanguageSystem,
                    "settings-language-system",
                ))
                .child(option(
                    settings,
                    LocalePreference::Explicit(LanguageTag::parse("en").unwrap()),
                    MessageId::LanguageEnglish,
                    "settings-language-en",
                ))
                .child(option(
                    settings,
                    LocalePreference::Explicit(LanguageTag::parse("zh-CN").unwrap()),
                    MessageId::LanguageChineseSimplified,
                    "settings-language-zh-cn",
                ))
                .child(option(
                    settings,
                    LocalePreference::Explicit(LanguageTag::parse("zh-TW").unwrap()),
                    MessageId::LanguageChineseTraditional,
                    "settings-language-zh-tw",
                ))
                .child(option(
                    settings,
                    LocalePreference::Explicit(LanguageTag::parse("ja").unwrap()),
                    MessageId::LanguageJapanese,
                    "settings-language-ja",
                ))
                .child(option(
                    settings,
                    LocalePreference::Explicit(LanguageTag::parse("ko").unwrap()),
                    MessageId::LanguageKorean,
                    "settings-language-ko",
                ))
                .child(option(
                    settings,
                    LocalePreference::Explicit(LanguageTag::parse("es").unwrap()),
                    MessageId::LanguageSpanish,
                    "settings-language-es",
                ))
                .child(when(
                    move || match settings.locale().snapshot_signal().get().preference() {
                        LocalePreference::Explicit(tag) => !is_builtin_language(tag),
                        LocalePreference::System => false,
                    },
                    move || match settings.locale().snapshot_signal().get().preference() {
                        LocalePreference::Explicit(tag) => {
                            explicit_option(settings, tag.clone()).into_element()
                        }
                        LocalePreference::System => view().into_element(),
                    },
                )),
        )
        .child(when(
            move || {
                settings.locale().snapshot_signal().get().preference() == &LocalePreference::System
            },
            move || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        text(move || static_text(&snapshot.get(), MessageId::LanguageRefreshHint))
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(12.0))
                            .text_color(MUTED)
                            .test_id("settings-language-refresh-hint"),
                    )
                    .child(refresh_button(settings))
            },
        ))
}

fn is_builtin_language(tag: &LanguageTag) -> bool {
    matches!(tag.as_str(), "en" | "zh-CN" | "zh-TW" | "ja" | "ko" | "es")
}
