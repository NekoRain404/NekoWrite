//! Lexical validation for relative creation targets.
//!
//! These types describe the shape of a caller-chosen file path relative to
//! one already-authorized directory; they perform no IO and grant no
//! authority. Bytes are kept exactly as supplied: no trimming, separator
//! rewriting, Unicode normalization or percent decoding. Only `/` is a
//! separator; backslash is a literal Linux filename byte and is neither
//! rejected nor translated, so a target validated here is not claimed to be
//! portable to Windows.

use std::fmt;

/// Why a relative creation target was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelativeFilePathError {
    /// The target is empty.
    Empty,
    /// The target contains a NUL byte.
    NulByte,
    /// The target starts with `/` (an absolute path).
    Absolute,
    /// The target has an empty segment: repeated, leading or trailing `/`.
    EmptySegment,
    /// A segment is `.`.
    CurrentDirectory,
    /// A segment is `..`.
    ParentDirectory,
}

impl fmt::Display for RelativeFilePathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Empty => "relative target is empty",
            Self::NulByte => "relative target contains a NUL byte",
            Self::Absolute => "relative target must not be absolute",
            Self::EmptySegment => "relative target contains an empty path segment",
            Self::CurrentDirectory => "relative target must not contain a `.` segment",
            Self::ParentDirectory => "relative target must not contain a `..` segment",
        };
        f.write_str(message)
    }
}

impl std::error::Error for RelativeFilePathError {}

/// One validated UTF-8, forward-slash relative file creation target.
///
/// Constructing this value proves only lexical shape; it does not authorize
/// writing anywhere. The OS adapter must still be given a caller-authorized
/// directory handle and must resolve the parent without escaping it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RelativeFilePath {
    path: String,
}

impl RelativeFilePath {
    /// Validate `path` as a relative creation target.
    ///
    /// Rejects empty input, NUL bytes, a leading `/`, any empty segment
    /// (so repeated, leading and trailing `/`), `.` and `..` segments. The
    /// original bytes are stored unchanged.
    pub fn new(path: &str) -> Result<Self, RelativeFilePathError> {
        if path.is_empty() {
            return Err(RelativeFilePathError::Empty);
        }
        if path.as_bytes().contains(&0) {
            return Err(RelativeFilePathError::NulByte);
        }
        if path.starts_with('/') {
            return Err(RelativeFilePathError::Absolute);
        }
        for segment in path.split('/') {
            match segment {
                "" => return Err(RelativeFilePathError::EmptySegment),
                "." => return Err(RelativeFilePathError::CurrentDirectory),
                ".." => return Err(RelativeFilePathError::ParentDirectory),
                _ => {}
            }
        }
        Ok(Self {
            path: path.to_owned(),
        })
    }

    /// The relative path exactly as validated.
    pub fn as_str(&self) -> &str {
        &self.path
    }

    /// The final file name component.
    pub fn leaf(&self) -> &str {
        match self.path.rsplit_once('/') {
            Some((_, leaf)) => leaf,
            None => &self.path,
        }
    }

    /// The parent directory path relative to the authorized root, or `None`
    /// when the target is a file directly inside the root.
    pub fn parent(&self) -> Option<&str> {
        self.path.rsplit_once('/').map(|(parent, _)| parent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_ascii_nested_and_chinese_targets() {
        let plain = RelativeFilePath::new("note.md").expect("plain target");
        assert_eq!(plain.as_str(), "note.md");
        assert_eq!(plain.parent(), None);
        assert_eq!(plain.leaf(), "note.md");

        let nested = RelativeFilePath::new("笔记/子目录/报告 中文.md").expect("nested target");
        assert_eq!(nested.as_str(), "笔记/子目录/报告 中文.md");
        assert_eq!(nested.parent(), Some("笔记/子目录"));
        assert_eq!(nested.leaf(), "报告 中文.md");

        let deep = RelativeFilePath::new("a/b/c.txt").expect("deep target");
        assert_eq!(deep.parent(), Some("a/b"));
        assert_eq!(deep.leaf(), "c.txt");
    }

    #[test]
    fn preserves_bytes_without_trim_or_cross_os_rewriting() {
        let spaced = RelativeFilePath::new("  notes /报告 .md").expect("spaces preserved");
        assert_eq!(spaced.as_str(), "  notes /报告 .md");
        assert_eq!(spaced.parent(), Some("  notes "));
        assert_eq!(spaced.leaf(), "报告 .md");

        let backslash = RelativeFilePath::new("notes\\today.md").expect("backslash is literal");
        assert_eq!(backslash.parent(), None);
        assert_eq!(backslash.leaf(), "notes\\today.md");

        let dots = RelativeFilePath::new(".hidden/a..b").expect("dots inside segments are literal");
        assert_eq!(dots.parent(), Some(".hidden"));
        assert_eq!(dots.leaf(), "a..b");
    }

    #[test]
    fn rejects_empty_repeated_trailing_absolute_and_nul_shapes() {
        assert_eq!(RelativeFilePath::new(""), Err(RelativeFilePathError::Empty));
        assert_eq!(
            RelativeFilePath::new("note\0.md"),
            Err(RelativeFilePathError::NulByte)
        );
        assert_eq!(
            RelativeFilePath::new("笔记/\0报告.md"),
            Err(RelativeFilePathError::NulByte)
        );
        for absolute in ["/", "/note.md", "/笔记/报告.md", "//note.md"] {
            assert_eq!(
                RelativeFilePath::new(absolute),
                Err(RelativeFilePathError::Absolute),
                "{absolute:?}"
            );
        }
        for empty_segment in ["note.md/", "a//b.md", "a///b.md", "笔记//报告.md"] {
            assert_eq!(
                RelativeFilePath::new(empty_segment),
                Err(RelativeFilePathError::EmptySegment),
                "{empty_segment:?}"
            );
        }
    }

    #[test]
    fn rejects_dot_and_parent_segments_anywhere() {
        for current in [".", "./note.md", "a/./b.md", "a/."] {
            assert_eq!(
                RelativeFilePath::new(current),
                Err(RelativeFilePathError::CurrentDirectory),
                "{current:?}"
            );
        }
        for parent in ["..", "../note.md", "a/../b.md", "a/..", "笔记/../x"] {
            assert_eq!(
                RelativeFilePath::new(parent),
                Err(RelativeFilePathError::ParentDirectory),
                "{parent:?}"
            );
        }
    }
}
