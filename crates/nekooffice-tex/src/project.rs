//! Pure project config parser for the NKO-107 read-only TeX folder baseline.
//!
//! Data only: no filesystem IO, executable discovery or provider execution.
//! Only `nekooffice.toml` schema 1 is accepted; unknown keys, invalid types,
//! future schemas, shell escape and `.latex` main paths are rejected.

use std::fmt;

pub const PROJECT_CONFIG_MAX_BYTES: usize = 65_536;
const PROJECT_MAX_RELATIVE_PATH_BYTES: usize = 4096;
const PROJECT_MAX_ENTRY_NAME_BYTES: usize = 255;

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
pub struct ProjectRelativePath {
    raw: String,
    segments: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectRelativePathError {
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
finite_error!(ProjectRelativePathError);

fn is_tex_leaf(leaf: &str) -> bool {
    let Some((stem, extension)) = leaf.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty() && extension.eq_ignore_ascii_case("tex")
}

impl ProjectRelativePath {
    pub fn new(raw: &str) -> Result<Self, ProjectRelativePathError> {
        Self::validate(raw, false)
    }

    pub fn new_tex(raw: &str) -> Result<Self, ProjectRelativePathError> {
        Self::validate(raw, true)
    }

    fn validate(raw: &str, must_be_tex: bool) -> Result<Self, ProjectRelativePathError> {
        if raw.is_empty() {
            return Err(ProjectRelativePathError::Empty);
        }
        if raw.as_bytes().contains(&0) {
            return Err(ProjectRelativePathError::NulByte);
        }
        if raw.starts_with('/') {
            return Err(ProjectRelativePathError::Absolute);
        }
        if raw.len() > PROJECT_MAX_RELATIVE_PATH_BYTES {
            return Err(ProjectRelativePathError::PathTooLong);
        }
        let mut segments = Vec::new();
        for segment in raw.split('/') {
            match segment {
                "" => return Err(ProjectRelativePathError::EmptySegment),
                "." => return Err(ProjectRelativePathError::CurrentDirectory),
                ".." => return Err(ProjectRelativePathError::ParentDirectory),
                _ => {}
            }
            if segment.len() > PROJECT_MAX_ENTRY_NAME_BYTES {
                return Err(ProjectRelativePathError::SegmentTooLong);
            }
            segments.push(segment.to_owned());
        }
        let leaf = segments.last().expect("non-empty path has a segment");
        if must_be_tex && !is_tex_leaf(leaf) {
            return Err(ProjectRelativePathError::NotTex);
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
}

impl fmt::Debug for ProjectRelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ProjectRelativePath(len={}, segments={})",
            self.raw.len(),
            self.segments.len()
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectProvider {
    EmbeddedTectonic,
    SystemTectonic,
    SystemLatexmk,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectConfig {
    main: ProjectRelativePath,
    provider: ProjectProvider,
    output: Option<ProjectRelativePath>,
    shell_escape: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectConfigError {
    TooLarge,
    InvalidUtf8,
    InvalidToml,
    UnknownKey,
    MissingKey,
    InvalidSchema,
    UnsupportedSchema,
    InvalidProvider,
    ShellEscapeForbidden,
    InvalidShellEscape,
    InvalidMain,
    InvalidOutput,
}
finite_error!(ProjectConfigError);

impl ProjectConfig {
    pub fn main(&self) -> &ProjectRelativePath {
        &self.main
    }

    pub fn provider(&self) -> ProjectProvider {
        self.provider
    }

    pub fn output(&self) -> Option<&ProjectRelativePath> {
        self.output.as_ref()
    }

    pub fn shell_escape(&self) -> bool {
        self.shell_escape
    }
}

pub fn parse_project_config(bytes: &[u8]) -> Result<ProjectConfig, ProjectConfigError> {
    if bytes.len() > PROJECT_CONFIG_MAX_BYTES {
        return Err(ProjectConfigError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ProjectConfigError::InvalidUtf8)?;
    if text.contains('\0') {
        return Err(ProjectConfigError::InvalidUtf8);
    }
    if text.starts_with('\u{feff}') {
        return Err(ProjectConfigError::InvalidToml);
    }
    let table: toml::Table = text.parse().map_err(|_| ProjectConfigError::InvalidToml)?;
    let schema = table.get("schema").ok_or(ProjectConfigError::MissingKey)?;
    let schema = match schema {
        toml::Value::Integer(value) => *value,
        _ => return Err(ProjectConfigError::InvalidSchema),
    };
    if schema > 1 {
        return Err(ProjectConfigError::UnsupportedSchema);
    }
    if schema <= 0 {
        return Err(ProjectConfigError::InvalidSchema);
    }
    for key in table.keys() {
        if !matches!(
            key.as_str(),
            "schema" | "main" | "provider" | "output" | "shell_escape"
        ) {
            return Err(ProjectConfigError::UnknownKey);
        }
    }
    let main = table.get("main").ok_or(ProjectConfigError::MissingKey)?;
    let provider = table
        .get("provider")
        .ok_or(ProjectConfigError::MissingKey)?;
    let provider = match provider {
        toml::Value::String(value) => match value.as_str() {
            "embedded-tectonic" => ProjectProvider::EmbeddedTectonic,
            "system-tectonic" => ProjectProvider::SystemTectonic,
            "system-latexmk" => ProjectProvider::SystemLatexmk,
            _ => return Err(ProjectConfigError::InvalidProvider),
        },
        _ => return Err(ProjectConfigError::InvalidProvider),
    };
    let shell_escape = match table.get("shell_escape") {
        None => false,
        Some(toml::Value::Boolean(false)) => false,
        Some(toml::Value::Boolean(true)) => return Err(ProjectConfigError::ShellEscapeForbidden),
        Some(_) => return Err(ProjectConfigError::InvalidShellEscape),
    };
    let main = match main {
        toml::Value::String(value) => {
            ProjectRelativePath::new_tex(value).map_err(|_| ProjectConfigError::InvalidMain)?
        }
        _ => return Err(ProjectConfigError::InvalidMain),
    };
    let output = match table.get("output") {
        None => None,
        Some(toml::Value::String(value)) => {
            Some(ProjectRelativePath::new(value).map_err(|_| ProjectConfigError::InvalidOutput)?)
        }
        Some(_) => return Err(ProjectConfigError::InvalidOutput),
    };
    Ok(ProjectConfig {
        main,
        provider,
        output,
        shell_escape,
    })
}
