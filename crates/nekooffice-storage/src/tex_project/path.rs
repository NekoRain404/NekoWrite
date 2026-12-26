//! Validated raw project root, relative path and root identity types.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::OsStrExt;

use super::{TEX_PROJECT_MAX_ENTRY_NAME_BYTES, TEX_PROJECT_MAX_RELATIVE_PATH_BYTES};

macro_rules! finite_error {
    ($name:ty) => {
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{self:?}")
            }
        }
        impl std::error::Error for $name {}
    };
}

#[derive(Clone, PartialEq, Eq)]
pub struct TexProjectRootPath {
    raw: OsString,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectRootPathError {
    Empty,
    NulByte,
    Relative,
    RootDirectory,
    TrailingSeparator,
    EmptySegment,
    CurrentDirectory,
    ParentDirectory,
}
finite_error!(TexProjectRootPathError);

impl TexProjectRootPath {
    pub fn new(raw: impl Into<OsString>) -> Result<Self, TexProjectRootPathError> {
        let raw = raw.into();
        let bytes = raw.as_bytes();
        if bytes.is_empty() {
            return Err(TexProjectRootPathError::Empty);
        }
        if bytes.contains(&0) {
            return Err(TexProjectRootPathError::NulByte);
        }
        if bytes[0] != b'/' {
            return Err(TexProjectRootPathError::Relative);
        }
        if bytes == b"/" {
            return Err(TexProjectRootPathError::RootDirectory);
        }
        if bytes.ends_with(b"/") {
            return Err(TexProjectRootPathError::TrailingSeparator);
        }
        for segment in bytes[1..].split(|byte| *byte == b'/') {
            match segment {
                [] => return Err(TexProjectRootPathError::EmptySegment),
                b"." => return Err(TexProjectRootPathError::CurrentDirectory),
                b".." => return Err(TexProjectRootPathError::ParentDirectory),
                _ => {}
            }
        }
        Ok(Self { raw })
    }

    pub fn as_os_str(&self) -> &OsStr {
        &self.raw
    }
}

impl fmt::Debug for TexProjectRootPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TexProjectRootPath(len={})", self.raw.as_bytes().len())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct TexProjectRelativePath {
    raw: String,
    segments: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectRelativePathError {
    Empty,
    NulByte,
    Absolute,
    EmptySegment,
    CurrentDirectory,
    ParentDirectory,
    SegmentTooLong,
    PathTooLong,
    NotTex,
}
finite_error!(TexProjectRelativePathError);

fn is_tex_leaf(leaf: &str) -> bool {
    let Some((stem, extension)) = leaf.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty() && extension.eq_ignore_ascii_case("tex")
}

impl TexProjectRelativePath {
    pub fn new(raw: &str) -> Result<Self, TexProjectRelativePathError> {
        Self::validate(raw, false)
    }

    pub fn new_tex(raw: &str) -> Result<Self, TexProjectRelativePathError> {
        Self::validate(raw, true)
    }

    fn validate(raw: &str, must_be_tex: bool) -> Result<Self, TexProjectRelativePathError> {
        if raw.is_empty() {
            return Err(TexProjectRelativePathError::Empty);
        }
        if raw.as_bytes().contains(&0) {
            return Err(TexProjectRelativePathError::NulByte);
        }
        if raw.starts_with('/') {
            return Err(TexProjectRelativePathError::Absolute);
        }
        if raw.len() > TEX_PROJECT_MAX_RELATIVE_PATH_BYTES {
            return Err(TexProjectRelativePathError::PathTooLong);
        }
        let mut segments = Vec::new();
        for segment in raw.split('/') {
            match segment {
                "" => return Err(TexProjectRelativePathError::EmptySegment),
                "." => return Err(TexProjectRelativePathError::CurrentDirectory),
                ".." => return Err(TexProjectRelativePathError::ParentDirectory),
                _ => {}
            }
            if segment.len() > TEX_PROJECT_MAX_ENTRY_NAME_BYTES {
                return Err(TexProjectRelativePathError::SegmentTooLong);
            }
            segments.push(segment.to_owned());
        }
        let leaf = segments.last().expect("non-empty path has a segment");
        if must_be_tex && !is_tex_leaf(leaf) {
            return Err(TexProjectRelativePathError::NotTex);
        }
        Ok(Self {
            raw: raw.to_owned(),
            segments,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }

    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    pub fn is_tex(&self) -> bool {
        self.segments.last().is_some_and(|leaf| is_tex_leaf(leaf))
    }
}

impl fmt::Debug for TexProjectRelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TexProjectRelativePath(len={}, segments={})",
            self.raw.len(),
            self.segments.len()
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TexProjectRootIdentity {
    dev: u64,
    ino: u64,
    uid: u32,
    mode: u32,
}

impl fmt::Debug for TexProjectRootIdentity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TexProjectRootIdentity(..)")
    }
}

impl TexProjectRootIdentity {
    pub fn new(dev: u64, ino: u64, uid: u32, mode: u32) -> Self {
        Self {
            dev,
            ino,
            uid,
            mode,
        }
    }

    pub fn dev(self) -> u64 {
        self.dev
    }
    pub fn ino(self) -> u64 {
        self.ino
    }
    pub fn uid(self) -> u32 {
        self.uid
    }
    pub fn mode(self) -> u32 {
        self.mode
    }
}
