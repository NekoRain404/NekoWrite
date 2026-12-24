use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 2] = [
    PluralBranch::new(One, "{count} item selected"),
    PluralBranch::new(Other, "{count} items selected"),
];

pub(super) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(SettingsTitle, "Settings"),
        RawMessage::plain(ColorSchemeTitle, "Color scheme"),
        RawMessage::plain(ColorSystem, "System"),
        RawMessage::plain(ColorLight, "Light"),
        RawMessage::plain(ColorDark, "Dark"),
        RawMessage::plain(LanguageTitle, "Language"),
        RawMessage::plain(LanguageSystem, "System"),
        RawMessage::plain(LanguageEnglish, "English"),
        RawMessage::plain(LanguageChineseSimplified, "简体中文"),
        RawMessage::plain(LanguageChineseTraditional, "繁體中文"),
        RawMessage::plain(LanguageJapanese, "日本語"),
        RawMessage::plain(LanguageKorean, "한국어"),
        RawMessage::plain(LanguageSpanish, "Español"),
        RawMessage::plain(
            LanguageRefreshHint,
            "System language changes apply only after returning to this window or using Refresh.",
        ),
        RawMessage::plain(LanguageRefresh, "Refresh"),
        RawMessage::plain(LanguageUnknownOption, "Other: {tag} (English fallback)"),
        RawMessage::plain(LanguageOtherOption, "Other: {tag}"),
        RawMessage::plain(SettingsOpen, "Settings…"),
        RawMessage::plain(Retry, "Retry saving"),
        RawMessage::plain(Close, "Close"),
        RawMessage::plain(
            StatusRootUnavailable,
            "Authorize a data folder to change and save the color scheme. Settings are disabled.",
        ),
        RawMessage::plain(StatusLoading, "Loading saved settings…"),
        RawMessage::plain(
            StatusDefault,
            "Using the default color scheme. Changes will create settings.json.",
        ),
        RawMessage::plain(StatusLoaded, "Color scheme loaded from the data folder."),
        RawMessage::plain(StatusSavingColor, "Saving color scheme…"),
        RawMessage::plain(StatusSavingLocale, "Saving language…"),
        RawMessage::plain(StatusSavedColor, "Color scheme saved to the data folder."),
        RawMessage::plain(StatusSavedLocale, "Language saved to the data folder."),
        RawMessage::plain(
            StatusFailedColor,
            "Color scheme applied for this session, but it was not saved; this write did not change settings.json.",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "Language applied for this session, but it was not saved; this write did not change settings.json.",
        ),
        RawMessage::plain(
            StatusUncertain,
            "The save result is uncertain; the color scheme applies for this session only. The saved file was not changed again.",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json is invalid; it was left unchanged. Using the system color scheme in this session; settings are read-only.",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json uses an unsupported schema; it was left unchanged. Using the system color scheme in this session; settings are read-only.",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "settings.json could not be read safely; it was left unchanged. Using the system color scheme in this session; settings are read-only.",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "The data folder permissions are not safe for settings; settings are disabled and the system color scheme is used.",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "The data folder authorization is no longer current; color scheme reverted to System and settings are read-only.",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "Settings are read-only; appearance and language use System for this session.",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
