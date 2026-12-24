//! Appearance preferences shared by persistence and the runtime coordinator.

use std::fmt;

/// Persisted choice for the light/dark variant. `System` stays `System`; only
/// the resolved effective scheme is concrete.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColorSchemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ColorSchemeChoice {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_wire(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// Frozen theme identifier grammar: ASCII `[a-z0-9][a-z0-9-]{0,63}`. The
/// value is never trimmed; syntax extensions require a schema change.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThemeId(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeIdError {
    Empty,
    TooLong,
    InvalidByte,
}

impl fmt::Display for ThemeIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "empty theme id",
            Self::TooLong => "theme id exceeds 64 bytes",
            Self::InvalidByte => "theme id is not ASCII [a-z0-9][a-z0-9-]{0,63}",
        })
    }
}

impl std::error::Error for ThemeIdError {}

impl ThemeId {
    pub const BUILTIN: &'static str = "builtin";

    pub fn parse(value: &str) -> Result<Self, ThemeIdError> {
        if value.is_empty() {
            return Err(ThemeIdError::Empty);
        }
        let bytes = value.as_bytes();
        if bytes.len() > 64 {
            return Err(ThemeIdError::TooLong);
        }
        let first = bytes[0];
        if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
            return Err(ThemeIdError::InvalidByte);
        }
        if bytes[1..]
            .iter()
            .any(|byte| !(byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-'))
        {
            return Err(ThemeIdError::InvalidByte);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn builtin() -> Self {
        Self(Self::BUILTIN.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ThemeId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppearancePreference {
    pub theme_id: ThemeId,
    pub color_scheme: ColorSchemeChoice,
}

impl Default for AppearancePreference {
    fn default() -> Self {
        Self {
            theme_id: ThemeId::builtin(),
            color_scheme: ColorSchemeChoice::System,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemColor {
    Light,
    Dark,
    NoPreference,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemMotion {
    Reduce,
    NoPreference,
}

/// Distinguishes an explicit system reply from unavailable/unknown input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observed<T> {
    Known(T),
    Unknown,
}
