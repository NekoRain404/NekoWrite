//! Public pure queue transition/DTO types shared with the app service.

use super::{
    SettingsDocument, SettingsGeneration, SettingsRootEpoch, SettingsWriteBaseline,
    SettingsWriteRequest,
};
use nekooffice_localization::LocalePreference;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SettingsField {
    ColorScheme,
    Locale,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsValue {
    ColorScheme(super::ColorSchemeChoice),
    Locale(LocalePreference),
}

impl SettingsValue {
    pub fn field(&self) -> SettingsField {
        match self {
            Self::ColorScheme(_) => SettingsField::ColorScheme,
            Self::Locale(_) => SettingsField::Locale,
        }
    }

    pub fn apply(&self, document: &SettingsDocument) -> SettingsDocument {
        match self {
            Self::ColorScheme(choice) => document.with_color_scheme(*choice),
            Self::Locale(preference) => document.with_locale(preference.clone()),
        }
    }

    pub fn matches(&self, document: &SettingsDocument) -> bool {
        match self {
            Self::ColorScheme(choice) => document.color_scheme() == *choice,
            Self::Locale(preference) => document.locale() == *preference,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsConfirmed {
    pub document: SettingsDocument,
    pub baseline: SettingsWriteBaseline,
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
