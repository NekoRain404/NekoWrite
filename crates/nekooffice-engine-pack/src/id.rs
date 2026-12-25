//! Validated identifiers, version tokens, commits and timestamps.

use std::fmt;

use crate::limits::{MAX_BUILD_ID_BYTES, MAX_STABLE_ID_BYTES, MAX_VERSION_BYTES};
use crate::manifest::ManifestError;

macro_rules! stable_id {
    ($name:ident, $error:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: &str) -> Result<Self, ManifestError> {
                if is_stable_id(value) {
                    Ok(Self(value.to_owned()))
                } else {
                    Err(ManifestError::$error)
                }
            }

            pub fn new(value: &str) -> Result<Self, ManifestError> {
                Self::parse(value)
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

stable_id!(
    EngineId,
    InvalidEngineId,
    "Stable identifier of an engine distribution."
);
stable_id!(
    TargetId,
    InvalidTargetId,
    "Stable identifier of a build target."
);
stable_id!(AbiId, InvalidAbiId, "Stable identifier of an ABI contract.");
stable_id!(
    CapabilityId,
    InvalidCapabilityId,
    "Stable identifier of a declared capability."
);
stable_id!(
    PatchId,
    InvalidPatchId,
    "Stable identifier of an applied patch."
);
stable_id!(
    ResourceId,
    InvalidResourceId,
    "Stable identifier of a manifest resource entry."
);

fn is_stable_id(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_STABLE_ID_BYTES {
        return false;
    }
    let mut segment_len = 0usize;
    for byte in value.bytes() {
        if byte.is_ascii_lowercase() || byte.is_ascii_digit() {
            segment_len += 1;
        } else if matches!(byte, b'.' | b'_' | b'-') {
            if segment_len == 0 {
                return false;
            }
            segment_len = 0;
        } else {
            return false;
        }
    }
    segment_len > 0
}

macro_rules! token_id {
    ($name:ident, $error:ident, $limit:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: &str) -> Result<Self, ManifestError> {
                if is_token(value, $limit) {
                    Ok(Self(value.to_owned()))
                } else {
                    Err(ManifestError::$error)
                }
            }

            pub fn new(value: &str) -> Result<Self, ManifestError> {
                Self::parse(value)
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

token_id!(
    VersionToken,
    InvalidVersionToken,
    MAX_VERSION_BYTES,
    "Opaque version token; no semver interpretation."
);
token_id!(
    BuildId,
    InvalidBuildId,
    MAX_BUILD_ID_BYTES,
    "Opaque build identity token."
);

fn is_token(value: &str, limit: usize) -> bool {
    if value.is_empty() || value.len() > limit {
        return false;
    }
    value.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b':' | b'-')
    })
}

/// Lowercase hexadecimal source commit, either 40 or 64 characters.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceCommit(String);

impl SourceCommit {
    pub fn parse(value: &str) -> Result<Self, ManifestError> {
        let valid_len = matches!(value.len(), 40 | 64);
        let valid_hex = value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        if valid_len && valid_hex {
            Ok(Self(value.to_owned()))
        } else {
            Err(ManifestError::InvalidSourceCommit)
        }
    }

    pub fn new(value: &str) -> Result<Self, ManifestError> {
        Self::parse(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SourceCommit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Strict UTC timestamp in `YYYY-MM-DDTHH:MM:SSZ` form with calendar checks.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BuildTime(String);

impl BuildTime {
    pub fn parse(value: &str) -> Result<Self, ManifestError> {
        if is_valid_build_time(value) {
            Ok(Self(value.to_owned()))
        } else {
            Err(ManifestError::InvalidBuildTime)
        }
    }

    pub fn new(value: &str) -> Result<Self, ManifestError> {
        Self::parse(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BuildTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn is_valid_build_time(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 20 {
        return false;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
    {
        return false;
    }
    let Some(year) = parse_digits(&bytes[0..4]) else {
        return false;
    };
    let Some(month) = parse_digits(&bytes[5..7]) else {
        return false;
    };
    let Some(day) = parse_digits(&bytes[8..10]) else {
        return false;
    };
    let Some(hour) = parse_digits(&bytes[11..13]) else {
        return false;
    };
    let Some(minute) = parse_digits(&bytes[14..16]) else {
        return false;
    };
    let Some(second) = parse_digits(&bytes[17..19]) else {
        return false;
    };
    (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day)
        && hour <= 23
        && minute <= 59
        && second <= 59
}

fn parse_digits(bytes: &[u8]) -> Option<u32> {
    let mut value = 0u32;
    for &byte in bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u32::from(byte - b'0');
    }
    Some(value)
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_leap_year(year: u32) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// Non-zero ABI contract version; consumers compare exact values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AbiVersion(u32);

impl AbiVersion {
    pub fn new(value: u32) -> Result<Self, ManifestError> {
        if value == 0 {
            Err(ManifestError::ZeroAbiVersion)
        } else {
            Ok(Self(value))
        }
    }

    pub fn value(self) -> u32 {
        self.0
    }
}

impl fmt::Display for AbiVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
