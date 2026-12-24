//! Display-font choices. Families are exact single-name tokens after trimming;
//! no Unicode normalization, case folding, path or font-index identity.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontSource {
    Bundled,
    System,
}

impl FontSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bundled => "bundled",
            Self::System => "system",
        }
    }

    pub fn from_wire(value: &str) -> Option<Self> {
        match value {
            "bundled" => Some(Self::Bundled),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontRole {
    Ui,
    SourceView,
    EditorView,
}

impl FontRole {
    pub const ALL: [Self; 3] = [Self::Ui, Self::SourceView, Self::EditorView];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ui => "ui",
            Self::SourceView => "src",
            Self::EditorView => "view",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontFamilyName(String);

impl FontFamilyName {
    /// Trims outer whitespace and keeps the remaining spelling exactly. The
    /// rejected characters would break the single-family NSH/Pango request or
    /// carry control data; the caller must surface this as an invalid value.
    pub fn parse(input: &str) -> Result<Self, FamilyNameError> {
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed.len() > 256 {
            return Err(FamilyNameError);
        }
        if trimmed
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, ',' | '"' | '\\' | '\n' | '\0'))
        {
            return Err(FamilyNameError);
        }
        Ok(Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FamilyNameError;

impl fmt::Display for FamilyNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid font family name")
    }
}

impl std::error::Error for FamilyNameError {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FontSelection {
    #[default]
    Default,
    Family(FontFamilyName),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppliedFont {
    Selected {
        source: FontSource,
        family: FontFamilyName,
    },
    Default {
        source: FontSource,
        family: FontFamilyName,
    },
    PlatformDefault,
}

impl AppliedFont {
    pub fn family(&self) -> Option<&FontFamilyName> {
        match self {
            Self::Selected { family, .. } | Self::Default { family, .. } => Some(family),
            Self::PlatformDefault => None,
        }
    }
}
