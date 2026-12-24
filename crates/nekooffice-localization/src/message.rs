//! Stable message identities and structured arguments. Services and views keep
//! ids and arguments until display time; no translated sentence is cached.

use crate::plural::PluralCategory;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MessageId {
    SettingsTitle,
    ColorSchemeTitle,
    ColorSystem,
    ColorLight,
    ColorDark,
    ThemeTitle,
    ThemeBuiltin,
    ReducedMotionTitle,
    ReducedMotionOnSystem,
    ReducedMotionOffSystem,
    ReducedMotionUnavailable,
    ReducedMotionLoading,
    ThemeUnavailableWarning,
    SystemColorUnknownInitialWarning,
    SystemColorUnknownKeepingLastWarning,
    MotionUnknownWarning,
    SubscriptionUnavailableWarning,
    TokenFallbackWarning,
    LanguageTitle,
    LanguageSystem,
    LanguageEnglish,
    LanguageChineseSimplified,
    LanguageChineseTraditional,
    LanguageJapanese,
    LanguageKorean,
    LanguageSpanish,
    LanguageRefreshHint,
    LanguageRefresh,
    LanguageUnknownOption,
    LanguageOtherOption,
    SettingsOpen,
    Retry,
    Close,
    StatusRootUnavailable,
    StatusLoading,
    StatusDefault,
    StatusLoaded,
    StatusSavingColor,
    StatusSavingLocale,
    StatusSavedColor,
    StatusSavedLocale,
    StatusFailedColor,
    StatusFailedLocale,
    StatusUncertain,
    StatusCorrupt,
    StatusUnsupported,
    StatusUnreadable,
    StatusRootUnsafe,
    StatusRootInvalid,
    ReadOnlyScope,
    SelectionCount,
}

impl MessageId {
    pub const ALL: &'static [MessageId] = &[
        Self::SettingsTitle,
        Self::ColorSchemeTitle,
        Self::ColorSystem,
        Self::ColorLight,
        Self::ColorDark,
        Self::ThemeTitle,
        Self::ThemeBuiltin,
        Self::ReducedMotionTitle,
        Self::ReducedMotionOnSystem,
        Self::ReducedMotionOffSystem,
        Self::ReducedMotionUnavailable,
        Self::ReducedMotionLoading,
        Self::ThemeUnavailableWarning,
        Self::SystemColorUnknownInitialWarning,
        Self::SystemColorUnknownKeepingLastWarning,
        Self::MotionUnknownWarning,
        Self::SubscriptionUnavailableWarning,
        Self::TokenFallbackWarning,
        Self::LanguageTitle,
        Self::LanguageSystem,
        Self::LanguageEnglish,
        Self::LanguageChineseSimplified,
        Self::LanguageChineseTraditional,
        Self::LanguageJapanese,
        Self::LanguageKorean,
        Self::LanguageSpanish,
        Self::LanguageRefreshHint,
        Self::LanguageRefresh,
        Self::LanguageUnknownOption,
        Self::LanguageOtherOption,
        Self::SettingsOpen,
        Self::Retry,
        Self::Close,
        Self::StatusRootUnavailable,
        Self::StatusLoading,
        Self::StatusDefault,
        Self::StatusLoaded,
        Self::StatusSavingColor,
        Self::StatusSavingLocale,
        Self::StatusSavedColor,
        Self::StatusSavedLocale,
        Self::StatusFailedColor,
        Self::StatusFailedLocale,
        Self::StatusUncertain,
        Self::StatusCorrupt,
        Self::StatusUnsupported,
        Self::StatusUnreadable,
        Self::StatusRootUnsafe,
        Self::StatusRootInvalid,
        Self::ReadOnlyScope,
        Self::SelectionCount,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::SettingsTitle => "settings.title",
            Self::ColorSchemeTitle => "settings.color_scheme",
            Self::ColorSystem => "settings.color.system",
            Self::ColorLight => "settings.color.light",
            Self::ColorDark => "settings.color.dark",
            Self::ThemeTitle => "settings.theme",
            Self::ThemeBuiltin => "settings.theme.builtin",
            Self::ReducedMotionTitle => "settings.reduced_motion",
            Self::ReducedMotionOnSystem => "settings.reduced_motion.on",
            Self::ReducedMotionOffSystem => "settings.reduced_motion.off",
            Self::ReducedMotionUnavailable => "settings.reduced_motion.unavailable",
            Self::ReducedMotionLoading => "settings.reduced_motion.loading",
            Self::ThemeUnavailableWarning => "settings.theme.unavailable",
            Self::SystemColorUnknownInitialWarning => "settings.system_color.unknown_initial",
            Self::SystemColorUnknownKeepingLastWarning => "settings.system_color.unknown_keep_last",
            Self::MotionUnknownWarning => "settings.motion.unknown",
            Self::SubscriptionUnavailableWarning => "settings.appearance.subscription_unavailable",
            Self::TokenFallbackWarning => "settings.theme.token_fallback",
            Self::LanguageTitle => "settings.language",
            Self::LanguageSystem => "settings.language.system",
            Self::LanguageEnglish => "language.en",
            Self::LanguageChineseSimplified => "language.zh_cn",
            Self::LanguageChineseTraditional => "language.zh_tw",
            Self::LanguageJapanese => "language.ja",
            Self::LanguageKorean => "language.ko",
            Self::LanguageSpanish => "language.es",
            Self::LanguageRefreshHint => "settings.language.refresh_hint",
            Self::LanguageRefresh => "settings.language.refresh",
            Self::LanguageUnknownOption => "settings.language.unknown",
            Self::LanguageOtherOption => "settings.language.other",
            Self::SettingsOpen => "home.settings_open",
            Self::Retry => "action.retry",
            Self::Close => "action.close",
            Self::StatusRootUnavailable => "settings.status.root_unavailable",
            Self::StatusLoading => "settings.status.loading",
            Self::StatusDefault => "settings.status.default",
            Self::StatusLoaded => "settings.status.loaded",
            Self::StatusSavingColor => "settings.status.saving_color",
            Self::StatusSavingLocale => "settings.status.saving_locale",
            Self::StatusSavedColor => "settings.status.saved_color",
            Self::StatusSavedLocale => "settings.status.saved_locale",
            Self::StatusFailedColor => "settings.status.failed_color",
            Self::StatusFailedLocale => "settings.status.failed_locale",
            Self::StatusUncertain => "settings.status.uncertain",
            Self::StatusCorrupt => "settings.status.corrupt",
            Self::StatusUnsupported => "settings.status.unsupported",
            Self::StatusUnreadable => "settings.status.unreadable",
            Self::StatusRootUnsafe => "settings.status.root_unsafe",
            Self::StatusRootInvalid => "settings.status.root_invalid",
            Self::ReadOnlyScope => "settings.read_only_scope",
            Self::SelectionCount => "selection.count",
        }
    }

    pub fn argument_name(self) -> Option<&'static str> {
        match self {
            Self::LanguageUnknownOption | Self::LanguageOtherOption => Some("tag"),
            Self::ThemeUnavailableWarning => Some("id"),
            Self::SelectionCount => Some("count"),
            _ => None,
        }
    }

    pub fn plural(self) -> bool {
        self == Self::SelectionCount
    }

    pub fn critical(self) -> bool {
        !matches!(
            self,
            Self::SettingsTitle
                | Self::LanguageRefreshHint
                | Self::StatusRootUnavailable
                | Self::StatusLoading
                | Self::StatusDefault
                | Self::StatusLoaded
                | Self::StatusSavingColor
                | Self::StatusSavingLocale
                | Self::StatusSavedColor
                | Self::StatusSavedLocale
                | Self::StatusFailedColor
                | Self::StatusFailedLocale
                | Self::StatusUncertain
                | Self::StatusCorrupt
                | Self::StatusUnsupported
                | Self::StatusUnreadable
                | Self::StatusRootUnsafe
                | Self::StatusRootInvalid
                | Self::ReadOnlyScope
                | Self::ThemeUnavailableWarning
                | Self::SystemColorUnknownInitialWarning
                | Self::SystemColorUnknownKeepingLastWarning
                | Self::MotionUnknownWarning
                | Self::SubscriptionUnavailableWarning
                | Self::TokenFallbackWarning
                | Self::SelectionCount
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageArg {
    Text(String),
    Count(i64),
}

impl MessageArg {
    pub fn count(name: &'static str, count: i64) -> (&'static str, Self) {
        (name, Self::Count(count))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: MessageId,
    pub args: Vec<(&'static str, MessageArg)>,
}

impl Message {
    pub fn new(id: MessageId) -> Self {
        Self {
            id,
            args: Vec::new(),
        }
    }

    pub fn with_text(id: MessageId, name: &'static str, value: impl Into<String>) -> Self {
        Self {
            id,
            args: vec![(name, MessageArg::Text(value.into()))],
        }
    }

    pub fn count(id: MessageId, count: i64) -> Self {
        Self {
            id,
            args: vec![("count", MessageArg::Count(count))],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluralBranch {
    pub category: PluralCategory,
    pub template: &'static str,
}

impl PluralBranch {
    pub const fn new(category: PluralCategory, template: &'static str) -> Self {
        Self { category, template }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum RawTemplate {
    Plain(&'static str),
    Plural(&'static [PluralBranch]),
}

#[derive(Clone, Copy, Debug)]
pub struct RawMessage {
    pub id: MessageId,
    pub template: RawTemplate,
}

impl RawMessage {
    pub const fn plain(id: MessageId, text: &'static str) -> Self {
        Self {
            id,
            template: RawTemplate::Plain(text),
        }
    }

    pub const fn plural(id: MessageId, branches: &'static [PluralBranch]) -> Self {
        Self {
            id,
            template: RawTemplate::Plural(branches),
        }
    }
}
