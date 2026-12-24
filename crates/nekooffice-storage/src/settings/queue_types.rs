//! Public pure queue transition/DTO types shared with the app service.

use super::{
    SettingsDocument, SettingsGeneration, SettingsRootEpoch, SettingsWriteBaseline,
    SettingsWriteRequest,
};
use nekooffice_appearance::{AppearancePreference, ThemeId};
use nekooffice_localization::LocalePreference;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SettingsField {
    ColorScheme,
    ThemeId,
    Locale,
}

impl SettingsField {
    /// Appearance subfields are merged into one write plan; locale is an
    /// independent domain and never shares their plan.
    pub const fn appearance(self) -> bool {
        matches!(self, Self::ColorScheme | Self::ThemeId)
    }

    pub const fn group(self) -> &'static [Self] {
        match self {
            Self::ColorScheme | Self::ThemeId => &[Self::ColorScheme, Self::ThemeId],
            Self::Locale => &[Self::Locale],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsValue {
    ColorScheme(super::ColorSchemeChoice),
    ThemeId(ThemeId),
    Locale(LocalePreference),
}

impl SettingsValue {
    pub fn field(&self) -> SettingsField {
        match self {
            Self::ColorScheme(_) => SettingsField::ColorScheme,
            Self::ThemeId(_) => SettingsField::ThemeId,
            Self::Locale(_) => SettingsField::Locale,
        }
    }

    pub fn apply(&self, document: &SettingsDocument) -> SettingsDocument {
        match self {
            Self::ColorScheme(choice) => document.with_color_scheme(*choice),
            Self::ThemeId(theme) => document.with_theme_id(theme),
            Self::Locale(preference) => document.with_locale(preference.clone()),
        }
    }

    pub fn matches(&self, document: &SettingsDocument) -> bool {
        match self {
            Self::ColorScheme(choice) => document.color_scheme() == *choice,
            Self::ThemeId(theme) => document.theme_id() == *theme,
            Self::Locale(preference) => document.locale() == *preference,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsConfirmed {
    pub document: SettingsDocument,
    pub baseline: SettingsWriteBaseline,
}

impl SettingsValue {
    pub fn appearance_preference(
        theme_id: ThemeId,
        color_scheme: super::ColorSchemeChoice,
    ) -> AppearancePreference {
        AppearancePreference {
            theme_id,
            color_scheme,
        }
    }
}

impl SettingsConfirmed {
    pub fn new(document: SettingsDocument, baseline: SettingsWriteBaseline) -> Self {
        Self { document, baseline }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsWritePlan {
    pub generation: SettingsGeneration,
    pub root_epoch: SettingsRootEpoch,
    pub document: SettingsDocument,
    pub request: SettingsWriteRequest,
    pub field: SettingsField,
    /// Every subfield actually overlaid by this plan. `field` is the earliest
    /// pending subfield for compatibility with per-field status callers.
    pub fields: Box<[SettingsField]>,
    pub pending_sequence: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsTransition {
    Start(SettingsWritePlan),
    Queued,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsQueueError {
    EncodeError,
    GenerationExhausted,
    StaleGeneration,
    BaselineStale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsCompletion {
    Saved,
    Failed,
    Uncertain,
    IgnoredStale,
}
