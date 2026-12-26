//! Fixed artifact preflight for warm/cold gate profiles.

use crate::sha256;
use crate::{GateError};
use std::fs;
use std::path::{Component, Path};

pub const BIN_SHA256: &str =
    "a98aa59ad5c1df39a6c9e56cbfc5088f2b11d6c179c0130b97998e4bd46a46da";
pub const BIN_BYTES: u64 = 26_401_904;
pub const TTB_SHA256: &str =
    "932d46629df8aab45eaa5021324d5c1fb31fcabc140ab3767b73b90911032fb1";
pub const TTB_BYTES: u64 = 21_175_898;
pub const FORMAT_FILE: &str =
    "d2c1eb0a9e43bbf1ec3128802a489138e630c6023afe7c5e36ffebab761e601b-latex-33.fmt";
pub const FORMAT_SHA256: &str =
    "90c30fb362eef3ae2b41095c347411fa00355cc097e8c90fcb1a0ff31657658a";
pub const FORMAT_BYTES: u64 = 22_044_528;

pub struct PreflightInfo {
    pub mode: String,
    pub format_integrity: &'static str,
}

fn lstat_chain(path: &Path, label: &'static str) -> Result<fs::Metadata, GateError> {
    if !path.is_absolute() {
        return Err(GateError::ArtifactUnsafe(label));
    }
    let mut prefix = Path::new("/").to_path_buf();
    let mut last: Option<fs::Metadata> = None;
    for component in path.components() {
        match component {
            Component::RootDir => continue,
            Component::Normal(part) => {
                prefix.push(part);
                let meta = match fs::symlink_metadata(&prefix) {
                    Ok(m) => m,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return Err(GateError::ArtifactMissing(label))
                    }
                    Err(_) => return Err(GateError::ArtifactUnsafe(label)),
                };
                if meta.file_type().is_symlink() {
                    return Err(GateError::ArtifactUnsafe(label));
                }
                if prefix != path && !meta.is_dir() {
                    return Err(GateError::ArtifactUnsafe(label));
                }
                last = Some(meta);
            }
            _ => return Err(GateError::ArtifactUnsafe(label)),
        }
    }
    last.ok_or(GateError::ArtifactUnsafe(label))
}

pub fn check_artifact(
    label: &'static str,
    path: &Path,
    expected_sha: &str,
    expected_size: u64,
) -> Result<(), GateError> {
    let meta = lstat_chain(path, label)?;
    if !meta.is_file() {
        return Err(GateError::ArtifactUnsafe(label));
    }
    if meta.len() != expected_size {
        return Err(GateError::ArtifactMismatch(label));
    }
    let actual = sha256::file_hex(path).map_err(|_| GateError::ArtifactUnsafe(label))?;
    if actual != expected_sha {
        return Err(GateError::ArtifactMismatch(label));
    }
    Ok(())
}

fn dir_entries(path: &Path, label: &'static str) -> Result<Vec<String>, GateError> {
    let meta = lstat_chain(path, label)?;
    if !meta.is_dir() {
        return Err(GateError::ArtifactUnsafe(label));
    }
    let rd = fs::read_dir(path).map_err(|_| GateError::ArtifactUnsafe(label))?;
    let mut names = Vec::new();
    for entry in rd {
        let entry = entry.map_err(|_| GateError::ArtifactUnsafe(label))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|_| GateError::ArtifactUnsafe(label))?;
        if meta.file_type().is_symlink() {
            return Err(GateError::ArtifactUnsafe(label));
        }
        names.push(name);
    }
    names.sort();
    Ok(names)
}

pub fn check_format_cache(
    cache_dir: &Path,
    file_name: &str,
    expected_sha: &str,
    expected_size: u64,
) -> Result<(), GateError> {
    let root_meta = match fs::symlink_metadata(cache_dir) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(GateError::ArtifactMissing("format"))
        }
        Err(_) => return Err(GateError::ArtifactUnsafe("format_cache")),
    };
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err(GateError::ArtifactUnsafe("format_cache"));
    }
    let root = lstat_chain(cache_dir, "format_cache")?;
    if !root.is_dir() {
        return Err(GateError::ArtifactUnsafe("format_cache"));
    }
    let root_names = dir_entries(cache_dir, "format_cache")?;
    if root_names.iter().any(|n| n != "formats") {
        return Err(GateError::ArtifactUnsafe("format_cache"));
    }
    if !root_names.iter().any(|n| n == "formats") {
        return Err(GateError::ArtifactMissing("format"));
    }
    let formats = cache_dir.join("formats");
    let format_meta = lstat_chain(&formats, "format_cache")?;
    if !format_meta.is_dir() {
        return Err(GateError::ArtifactUnsafe("format_cache"));
    }
    let names = dir_entries(&formats, "format_cache")?;
    if names.iter().any(|n| n != file_name) {
        return Err(GateError::ArtifactUnsafe("format_cache"));
    }
    if !names.iter().any(|n| n == file_name) {
        return Err(GateError::ArtifactMissing("format"));
    }
    let file = formats.join(file_name);
    check_artifact("format", &file, expected_sha, expected_size)
}

pub fn run(
    mode: &str,
    binary: &Path,
    ttb: &Path,
    format_cache: &Path,
) -> Result<PreflightInfo, GateError> {
    match mode {
        "warm" => {
            check_artifact("binary", binary, BIN_SHA256, BIN_BYTES)?;
            check_artifact("bundle", ttb, TTB_SHA256, TTB_BYTES)?;
            check_format_cache(format_cache, FORMAT_FILE, FORMAT_SHA256, FORMAT_BYTES)?;
            Ok(PreflightInfo {
                mode: "warm".into(),
                format_integrity: "verified",
            })
        }
        "cold" => {
            check_artifact("binary", binary, BIN_SHA256, BIN_BYTES)?;
            check_artifact("bundle", ttb, TTB_SHA256, TTB_BYTES)?;
            Ok(PreflightInfo {
                mode: "cold".into(),
                format_integrity: "not_verified_unused_cache",
            })
        }
        _ => Err(GateError::InvocationInvalid),
    }
}
