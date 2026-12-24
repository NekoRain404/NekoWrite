//! Persisted UI-language identity. This is a deliberately bounded BCP 47
//! subset: language, optional script, optional region and variants. Extensions
//! and POSIX encodings are not user-facing identities.

use std::collections::BTreeSet;
use std::fmt;

const MAX_TAG_BYTES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LanguageTag(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanguageTagError {
    Empty,
    TooLong,
    SurroundingWhitespace,
    InvalidSyntax,
}

impl fmt::Display for LanguageTagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for LanguageTagError {}

impl LanguageTag {
    pub fn parse(input: &str) -> Result<Self, LanguageTagError> {
        if input.is_empty() {
            return Err(LanguageTagError::Empty);
        }
        if input.trim() != input {
            return Err(LanguageTagError::SurroundingWhitespace);
        }
        if input.len() > MAX_TAG_BYTES {
            return Err(LanguageTagError::TooLong);
        }
        if !input
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            return Err(LanguageTagError::InvalidSyntax);
        }
        let normalized = input.replace('_', "-");
        let parts: Vec<&str> = normalized.split('-').collect();
        let mut seen_script = false;
        let mut seen_region = false;
        let mut seen_variant = false;
        let mut variants = BTreeSet::new();
        let mut canonical = Vec::with_capacity(parts.len());
        for (index, part) in parts.iter().enumerate() {
            if part.is_empty() {
                return Err(LanguageTagError::InvalidSyntax);
            }
            if index == 0 {
                if !(2..=3).contains(&part.len())
                    || !part.bytes().all(|byte| byte.is_ascii_alphabetic())
                {
                    return Err(LanguageTagError::InvalidSyntax);
                }
                canonical.push(part.to_ascii_lowercase());
                continue;
            }
            let bytes = part.as_bytes();
            let is_script = bytes.len() == 4 && bytes.iter().all(u8::is_ascii_alphabetic);
            let is_region = (bytes.len() == 2 && bytes.iter().all(u8::is_ascii_alphabetic))
                || (bytes.len() == 3 && bytes.iter().all(u8::is_ascii_digit));
            if is_script && !seen_script && !seen_region && !seen_variant {
                seen_script = true;
                let mut value = part.to_ascii_lowercase();
                let first = value.remove(0).to_ascii_uppercase();
                canonical.push(format!("{first}{value}"));
            } else if is_region && !seen_region && !seen_variant {
                seen_region = true;
                canonical.push(part.to_ascii_uppercase());
            } else if is_variant(bytes) {
                let value = part.to_ascii_lowercase();
                if !variants.insert(value.clone()) {
                    return Err(LanguageTagError::InvalidSyntax);
                }
                seen_variant = true;
                canonical.push(value);
            } else {
                return Err(LanguageTagError::InvalidSyntax);
            }
        }
        Ok(Self(canonical.join("-")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn language(&self) -> &str {
        self.0.split('-').next().unwrap_or_default()
    }

    pub fn script(&self) -> Option<&str> {
        self.0
            .split('-')
            .skip(1)
            .find(|part| part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()))
    }

    pub fn region(&self) -> Option<&str> {
        self.0.split('-').skip(1).find(|part| {
            (part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
                || (part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit()))
        })
    }

    pub fn matches_case_insensitively(&self, other: &str) -> bool {
        self.0.eq_ignore_ascii_case(other)
    }
}

fn is_variant(bytes: &[u8]) -> bool {
    (5..=8).contains(&bytes.len()) && bytes.iter().all(u8::is_ascii_alphanumeric)
        || (bytes.len() == 4
            && bytes[0].is_ascii_digit()
            && bytes.iter().all(u8::is_ascii_alphanumeric))
}

impl fmt::Display for LanguageTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum LocalePreference {
    #[default]
    System,
    Explicit(LanguageTag),
}
