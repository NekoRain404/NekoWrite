//! Read-only data-location probes: candidate path validation and the injected
//! OS probe port. No filesystem IO, creation or migration lives here.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// One validated absolute candidate root. Validation happens on raw Linux
/// bytes before any `Path::components` normalization, and the original bytes
/// are kept for IO; escaping is only for presentation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CandidateRoot {
    raw: OsString,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CandidateRootError {
    Empty,
    NulByte,
    Relative,
    RootDirectory,
    TrailingSeparator,
    EmptySegment,
    CurrentDirectory,
    ParentDirectory,
}

impl fmt::Display for CandidateRootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Empty => "candidate root is empty",
            Self::NulByte => "candidate root contains a NUL byte",
            Self::Relative => "candidate root must be absolute",
            Self::RootDirectory => "candidate root must not be `/`",
            Self::TrailingSeparator => "candidate root must not end with `/`",
            Self::EmptySegment => "candidate root contains an empty segment",
            Self::CurrentDirectory => "candidate root must not contain a `.` segment",
            Self::ParentDirectory => "candidate root must not contain a `..` segment",
        };
        f.write_str(message)
    }
}

impl std::error::Error for CandidateRootError {}

impl CandidateRoot {
    /// Validate raw Linux path bytes without path normalization.
    ///
    /// The checks run before `Path::components()` so `/tmp/.`, `/tmp/..`,
    /// trailing `/` and repeated `/` cannot be silently normalized into a
    /// different path that would later be used for IO.
    pub fn new(raw: impl Into<OsString>) -> Result<Self, CandidateRootError> {
        let raw = raw.into();
        let bytes = raw.as_bytes();
        if bytes.is_empty() {
            return Err(CandidateRootError::Empty);
        }
        if bytes.contains(&0) {
            return Err(CandidateRootError::NulByte);
        }
        if bytes[0] != b'/' {
            return Err(CandidateRootError::Relative);
        }
        if bytes == b"/" {
            return Err(CandidateRootError::RootDirectory);
        }
        if bytes.ends_with(b"/") {
            return Err(CandidateRootError::TrailingSeparator);
        }
        for segment in bytes[1..].split(|byte| *byte == b'/') {
            match segment {
                [] => return Err(CandidateRootError::EmptySegment),
                b"." => return Err(CandidateRootError::CurrentDirectory),
                b".." => return Err(CandidateRootError::ParentDirectory),
                _ => {}
            }
        }
        Ok(Self { raw })
    }

    pub fn as_os_str(&self) -> &OsStr {
        &self.raw
    }

    pub fn as_path(&self) -> &Path {
        Path::new(&self.raw)
    }

    pub fn escaped_display(&self) -> String {
        escape_os_str(&self.raw)
    }
}

impl fmt::Display for CandidateRoot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.escaped_display())
    }
}

/// Escape only bytes that are not valid UTF-8 (`\xNN`); valid UTF-8 stays
/// unchanged. Presentation-only: never feed the escaped text back to the OS.
pub fn escape_os_str(value: &OsStr) -> String {
    let bytes = value.as_bytes();
    let mut escaped = String::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                escaped.push_str(valid);
                break;
            }
            Err(error) => {
                let valid_up_to = error.valid_up_to();
                // `valid_up_to` is guaranteed to end on a UTF-8 boundary.
                escaped.push_str(
                    std::str::from_utf8(&rest[..valid_up_to]).expect("valid UTF-8 prefix"),
                );
                let invalid_len = error.error_len().unwrap_or(rest.len() - valid_up_to);
                for byte in &rest[valid_up_to..valid_up_to + invalid_len] {
                    use std::fmt::Write as _;
                    write!(&mut escaped, "\\x{byte:02X}").expect("writing to a String cannot fail");
                }
                rest = &rest[valid_up_to + invalid_len..];
            }
        }
    }
    escaped
}

/// What a read-only lstat probe observed without following symlinks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootPresence {
    Absent,
    PresentUnverified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootProbeError {
    message: String,
}

impl RootProbeError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for RootProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RootProbeError {}

/// Injected read-only probe port. Implementations must not create, mutate or
/// recursively inspect the candidate; absent means only the exact path was
/// not found.
pub trait RootProbe: Send + Sync {
    fn probe(&self, root: &CandidateRoot) -> Result<RootPresence, RootProbeError>;
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStringExt;

    use super::*;

    fn candidate(raw: &[u8]) -> Result<CandidateRoot, CandidateRootError> {
        CandidateRoot::new(OsString::from_vec(raw.to_vec()))
    }

    #[test]
    fn accepts_absolute_paths_and_preserves_raw_bytes() {
        let root = candidate(b"/home/user/.local/share/nekooffice").expect("valid absolute root");
        assert_eq!(
            root.as_os_str().as_bytes(),
            b"/home/user/.local/share/nekooffice"
        );
        assert_eq!(
            root.as_path(),
            Path::new("/home/user/.local/share/nekooffice")
        );
        assert_eq!(root.escaped_display(), "/home/user/.local/share/nekooffice");

        let spaced = candidate(b"/tmp/data location/nekooffice").expect("spaces preserved");
        assert_eq!(
            spaced.as_os_str().as_bytes(),
            b"/tmp/data location/nekooffice"
        );
    }

    #[test]
    fn rejects_empty_nul_relative_root_and_trailing_separator() {
        assert_eq!(candidate(b""), Err(CandidateRootError::Empty));
        assert_eq!(candidate(b"/tmp/\0x"), Err(CandidateRootError::NulByte));
        assert_eq!(
            candidate(b"relative/nekooffice"),
            Err(CandidateRootError::Relative)
        );
        assert_eq!(
            candidate(b"./nekooffice"),
            Err(CandidateRootError::Relative)
        );
        assert_eq!(candidate(b"/"), Err(CandidateRootError::RootDirectory));
        assert_eq!(
            candidate(b"/home/user/nekooffice/"),
            Err(CandidateRootError::TrailingSeparator)
        );
        assert_eq!(candidate(b"//"), Err(CandidateRootError::TrailingSeparator));
    }

    #[test]
    fn rejects_raw_dot_parent_and_empty_segments_before_path_normalization() {
        for raw in [b"/tmp/.".as_slice(), b"/tmp/a/.", b"/tmp/./a"] {
            assert_eq!(
                candidate(raw),
                Err(CandidateRootError::CurrentDirectory),
                "{raw:?}"
            );
        }
        for raw in [b"/tmp/..".as_slice(), b"/tmp/a/..", b"/tmp/../a"] {
            assert_eq!(
                candidate(raw),
                Err(CandidateRootError::ParentDirectory),
                "{raw:?}"
            );
        }
        assert_eq!(
            candidate(b"/tmp//nekooffice"),
            Err(CandidateRootError::EmptySegment)
        );
    }

    #[test]
    fn preserves_non_utf8_bytes_and_escapes_only_for_presentation() {
        let raw = b"/tmp/\xff\xfe/nekooffice";
        let root = candidate(raw).expect("non-UTF-8 bytes are a valid Linux path");
        assert_eq!(root.as_os_str().as_bytes(), raw);
        assert_eq!(root.as_path().as_os_str().as_bytes(), raw);
        assert_eq!(root.escaped_display(), "/tmp/\\xFF\\xFE/nekooffice");
        assert_eq!(
            escape_os_str(root.as_os_str()),
            "/tmp/\\xFF\\xFE/nekooffice"
        );
        assert_eq!(escape_os_str(OsStr::new("普通/路径")), "普通/路径");
    }
}
