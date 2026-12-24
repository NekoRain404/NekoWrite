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
    FontSource,
    CjkFontFamily,
    UiFont,
    SourceFont,
    EditorViewFont,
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
            Self::FontSource
            | Self::CjkFontFamily
            | Self::UiFont
            | Self::SourceFont
            | Self::EditorViewFont => &[
                Self::FontSource,
                Self::CjkFontFamily,
                Self::UiFont,
                Self::SourceFont,
                Self::EditorViewFont,
            ],
        }
    }

    pub const fn fonts(self) -> bool {
        matches!(
            self,
            Self::FontSource
                | Self::CjkFontFamily
                | Self::UiFont
                | Self::SourceFont
                | Self::EditorViewFont
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsValue {
    ColorScheme(super::ColorSchemeChoice),
    ThemeId(ThemeId),
    Locale(LocalePreference),
    Font(nekooffice_fonts::FontFieldUpdate),
}

impl SettingsValue {
    pub fn font(
        field: nekooffice_fonts::FontField,
        value: nekooffice_fonts::FontFieldValue,
    ) -> Result<Self, SettingsQueueError> {
        nekooffice_fonts::FontFieldUpdate::new(field, value)
            .map(Self::Font)
            .map_err(|_| SettingsQueueError::InvalidFontField)
    }

    pub fn field(&self) -> SettingsField {
        match self {
            Self::ColorScheme(_) => SettingsField::ColorScheme,
            Self::ThemeId(_) => SettingsField::ThemeId,
            Self::Locale(_) => SettingsField::Locale,
            Self::Font(update) => match update.field() {
                nekooffice_fonts::FontField::Source => SettingsField::FontSource,
                nekooffice_fonts::FontField::CjkFamily => SettingsField::CjkFontFamily,
                nekooffice_fonts::FontField::Ui => SettingsField::UiFont,
                nekooffice_fonts::FontField::SourceView => SettingsField::SourceFont,
                nekooffice_fonts::FontField::EditorView => SettingsField::EditorViewFont,
            },
        }
    }

    pub fn apply(&self, document: &SettingsDocument) -> SettingsDocument {
        match self {
            Self::ColorScheme(choice) => document.with_color_scheme(*choice),
            Self::ThemeId(theme) => document.with_theme_id(theme),
            Self::Locale(preference) => document.with_locale(preference.clone()),
            Self::Font(update) => document
                .with_font_field(update.field(), update.value().clone())
                .expect("FontFieldUpdate validates its field/value pair"),
        }
    }

    pub fn matches(&self, document: &SettingsDocument) -> bool {
        match self {
            Self::ColorScheme(choice) => document.color_scheme() == *choice,
            Self::ThemeId(theme) => document.theme_id() == *theme,
            Self::Locale(preference) => document.locale() == *preference,
            Self::Font(update) => document.font_field_matches(update.field(), update.value()),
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
    InvalidFontField,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsCompletion {
    Saved,
    Failed,
    Uncertain,
    IgnoredStale,
}
