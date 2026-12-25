//! Lexically validated package-relative resource paths.

use std::fmt;

use crate::limits::{MAX_RESOURCE_PATH_BYTES, MAX_RESOURCE_PATH_SEGMENT_BYTES};
use crate::manifest::ManifestError;

/// Relative logical path inside a package. Validation is lexical only; the
/// adapter owns real root, symlink and mount policy.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourcePath(String);

impl ResourcePath {
    pub fn parse(value: &str) -> Result<Self, ManifestError> {
        if is_valid_resource_path(value) {
            Ok(Self(value.to_owned()))
        } else {
            Err(ManifestError::InvalidResourcePath)
        }
    }

    pub fn new(value: &str) -> Result<Self, ManifestError> {
        Self::parse(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ResourcePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_valid_resource_path(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_RESOURCE_PATH_BYTES || value.contains('\\') {
        return false;
    }
    for segment in value.split('/') {
        if segment.is_empty()
            || segment.len() > MAX_RESOURCE_PATH_SEGMENT_BYTES
            || segment == "."
            || segment == ".."
        {
            return false;
        }
        if segment.ends_with('.') || segment.ends_with(' ') {
            return false;
        }
        if segment
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        {
            return false;
        }
        if is_windows_reserved_device(segment) {
            return false;
        }
    }
    true
}

fn is_windows_reserved_device(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or(segment);
    if stem.is_empty() {
        return false;
    }
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || is_numbered_device(&upper, "COM")
        || is_numbered_device(&upper, "LPT")
}

fn is_numbered_device(stem: &str, prefix: &str) -> bool {
    stem.strip_prefix(prefix)
        .is_some_and(|rest| rest.len() == 1 && matches!(rest.as_bytes()[0], b'1'..=b'9'))
}
