//! Construction errors for the Linux engine-pack scope.
//!
//! None of these variants carry the raw root path: callers log these errors
//! into UI/diagnostics and must not leak a user's filesystem layout.

use std::fmt;

use nekooffice_engine_pack::EngineId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinuxEnginePackOpenError {
    InvalidRoot,
    NoManifests,
    DuplicateEngine { engine: EngineId },
    RootMissing,
    RootNotDirectory,
    RootUnsafePath,
    RootPermissionDenied,
    RootUnsupported,
    RootUnavailable,
}

impl fmt::Display for LinuxEnginePackOpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRoot => f.write_str("engine pack root path is invalid"),
            Self::NoManifests => f.write_str("engine pack scope requires manifest mappings"),
            Self::DuplicateEngine { engine } => {
                write!(f, "duplicate manifest mapping for engine {engine}")
            }
            Self::RootMissing => f.write_str("engine pack root is missing"),
            Self::RootNotDirectory => f.write_str("engine pack root is not a directory"),
            Self::RootUnsafePath => f.write_str("engine pack root path is unsafe"),
            Self::RootPermissionDenied => f.write_str("engine pack root permission denied"),
            Self::RootUnsupported => f.write_str("engine pack root open is unsupported"),
            Self::RootUnavailable => f.write_str("engine pack root is unavailable"),
        }
    }
}

impl std::error::Error for LinuxEnginePackOpenError {}
