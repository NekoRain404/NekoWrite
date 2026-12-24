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
        RawMessage::plain(ThemeTitle, "Theme"),
        RawMessage::plain(ThemeBuiltin, "Built-in"),
        RawMessage::plain(ReducedMotionTitle, "Reduced motion"),
        RawMessage::plain(ReducedMotionOnSystem, "On (system)"),
        RawMessage::plain(ReducedMotionOffSystem, "Off (system)"),
        RawMessage::plain(ReducedMotionUnavailable, "On — system setting unavailable"),
        RawMessage::plain(ReducedMotionLoading, "Loading system motion setting…"),
        RawMessage::plain(
            ThemeUnavailableWarning,
            "Saved theme \"{id}\" is unavailable. Using Built-in. It will be kept until you choose a theme.",
        ),
        RawMessage::plain(
            SystemColorUnknownInitialWarning,
            "System color scheme is unavailable. Using Light for this session.",
        ),
        RawMessage::plain(
            SystemColorUnknownKeepingLastWarning,
            "System color scheme could not be read. Keeping the last known color scheme until it can be read again.",
        ),
        RawMessage::plain(
            MotionUnknownWarning,
            "System reduced-motion setting could not be read; motion is disabled.",
        ),
        RawMessage::plain(
            SubscriptionUnavailableWarning,
            "System changes may not update until this window is focused again.",
        ),
        RawMessage::plain(
            TokenFallbackWarning,
            "Some theme colors were missing; safe fallback colors are in use.",
        ),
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
            "Authorize a data folder to change and save appearance settings. Settings are disabled.",
        ),
        RawMessage::plain(StatusLoading, "Loading saved settings…"),
        RawMessage::plain(
            StatusDefault,
            "Using the default appearance settings. Changes will create settings.json.",
        ),
        RawMessage::plain(
            StatusLoaded,
            "Appearance settings loaded from the data folder.",
        ),
        RawMessage::plain(StatusSavingColor, "Saving appearance settings…"),
        RawMessage::plain(StatusSavingLocale, "Saving language…"),
        RawMessage::plain(
            StatusSavedColor,
            "Appearance settings saved to the data folder.",
        ),
        RawMessage::plain(StatusSavedLocale, "Language saved to the data folder."),
        RawMessage::plain(
            StatusFailedColor,
            "Appearance applied for this session, but it was not saved; this write did not change settings.json.",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "Language applied for this session, but it was not saved; this write did not change settings.json.",
        ),
        RawMessage::plain(
            StatusUncertain,
            "The save result is uncertain; appearance settings apply for this session only. The saved file was not changed again.",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json is invalid; it was left unchanged. Using the built-in appearance and system motion rules in this session; settings are read-only.",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json uses an unsupported schema; it was left unchanged. Using the built-in appearance and system motion rules in this session; settings are read-only.",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "settings.json could not be read safely; it was left unchanged. Using the built-in appearance and system motion rules in this session; settings are read-only.",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "The data folder permissions are not safe for settings; settings are disabled and the built-in appearance with system motion rules is used.",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "The data folder authorization is no longer current; the built-in appearance with system motion rules was restored for this session and settings are read-only.",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "Settings are read-only; the built-in appearance with system motion rules is used for this session.",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
