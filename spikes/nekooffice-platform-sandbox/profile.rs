//! Fixed synthetic worker profiles for the NKO-120 Linux qualification spike.
//!
//! Limits are deliberately small so the harmless fixture can exercise them.
//! They are not production engine budgets; real limits must be measured by
//! NKO-108/116 on real engines before any production claim.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::LaunchError;

const MIB: u64 = 1024 * 1024;
const KIB: u64 = 1024;
const MAX_TOKEN_BYTES: usize = 128;

pub(crate) fn validate_token(token: &str) -> Result<(), LaunchError> {
    if token.is_empty()
        || token.len() > MAX_TOKEN_BYTES
        || !token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(LaunchError::InvalidPaths(
            "case token must be bounded ASCII [A-Za-z0-9_-]".into(),
        ));
    }
    Ok(())
}

pub(crate) fn checked_path(path: &Path, label: &str) -> Result<PathBuf, LaunchError> {
    if !path.is_absolute() {
        return Err(LaunchError::InvalidPaths(format!(
            "{label} must be absolute"
        )));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(LaunchError::InvalidPaths(format!(
            "{label} must not contain .."
        )));
    }
    let mut prefix = PathBuf::new();
    for component in path.components() {
        prefix.push(component.as_os_str());
        let metadata = fs::symlink_metadata(&prefix).map_err(|error| {
            LaunchError::InvalidPaths(format!("{label} component {}: {error}", prefix.display()))
        })?;
        if metadata.file_type().is_symlink() {
            return Err(LaunchError::InvalidPaths(format!(
                "{label} must not contain symlink: {}",
                prefix.display()
            )));
        }
    }
    fs::canonicalize(path)
        .map_err(|error| LaunchError::InvalidPaths(format!("canonicalize {label}: {error}")))
}

pub(crate) fn nested(left: &Path, right: &Path) -> bool {
    left == right || left.starts_with(right) || right.starts_with(left)
}

pub(crate) fn fixed_fixture_path() -> Result<PathBuf, LaunchError> {
    let executable = std::env::current_exe()
        .map_err(|error| LaunchError::InvalidPaths(format!("current_exe unavailable: {error}")))?;
    let parent = executable
        .parent()
        .ok_or_else(|| LaunchError::InvalidPaths("current_exe has no parent directory".into()))?;
    Ok(parent.join("fixture"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileKind {
    TexWorker,
    AgentCli,
    LokWorker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    pub kind: ProfileKind,
    pub bundle: bool,
    pub tmpfs_bytes: u64,
    pub cpu_soft: u64,
    pub cpu_hard: u64,
    pub address_space: u64,
    pub file_size: u64,
    pub nofile: u64,
    pub core: u64,
}

impl Profile {
    pub const TEX_WORKER: Self = Self {
        kind: ProfileKind::TexWorker,
        bundle: true,
        tmpfs_bytes: 8 * MIB,
        cpu_soft: 1,
        cpu_hard: 2,
        address_space: 128 * MIB,
        file_size: 64 * KIB,
        nofile: 64,
        core: 0,
    };

    pub const AGENT_CLI: Self = Self {
        kind: ProfileKind::AgentCli,
        bundle: false,
        tmpfs_bytes: 8 * MIB,
        cpu_soft: 2,
        cpu_hard: 3,
        address_space: 256 * MIB,
        file_size: 128 * KIB,
        nofile: 96,
        core: 0,
    };

    pub const LOK_WORKER: Self = Self {
        kind: ProfileKind::LokWorker,
        bundle: false,
        tmpfs_bytes: 16 * MIB,
        cpu_soft: 2,
        cpu_hard: 3,
        address_space: 384 * MIB,
        file_size: 256 * KIB,
        nofile: 128,
        core: 0,
    };

    pub const ALL: [Self; 3] = [Self::TEX_WORKER, Self::AGENT_CLI, Self::LOK_WORKER];

    pub fn name(self) -> &'static str {
        match self.kind {
            ProfileKind::TexWorker => "tex_worker",
            ProfileKind::AgentCli => "agent_cli",
            ProfileKind::LokWorker => "lok_worker",
        }
    }

    pub fn prlimit_args(self) -> Vec<String> {
        vec![
            format!("--cpu={}:{}", self.cpu_soft, self.cpu_hard),
            format!("--as={}:{}", self.address_space, self.address_space),
            format!("--fsize={}:{}", self.file_size, self.file_size),
            format!("--nofile={}:{}", self.nofile, self.nofile),
            format!("--core={}:{}", self.core, self.core),
        ]
    }

    pub fn alloc_probe_bytes() -> usize {
        512 * 1024 * 1024
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_profile_limits_and_names_are_stable() {
        let expected = [
            ("tex_worker", true, 8, 1, 2, 128, 64, 64),
            ("agent_cli", false, 8, 2, 3, 256, 128, 96),
            ("lok_worker", false, 16, 2, 3, 384, 256, 128),
        ];
        for (profile, expect) in Profile::ALL.into_iter().zip(expected) {
            assert_eq!(profile.name(), expect.0);
            assert_eq!(profile.bundle, expect.1);
            assert_eq!(profile.tmpfs_bytes, expect.2 * MIB);
            assert_eq!(profile.cpu_soft, expect.3);
            assert_eq!(profile.cpu_hard, expect.4);
            assert_eq!(profile.address_space, expect.5 * MIB);
            assert_eq!(profile.file_size, expect.6 * KIB);
            assert_eq!(profile.nofile, expect.7);
            assert_eq!(profile.core, 0);
        }
    }

    #[test]
    fn prlimit_arguments_match_the_profile_table() {
        assert_eq!(
            Profile::TEX_WORKER.prlimit_args(),
            vec![
                "--cpu=1:2",
                "--as=134217728:134217728",
                "--fsize=65536:65536",
                "--nofile=64:64",
                "--core=0:0"
            ]
        );
        assert_eq!(
            Profile::LOK_WORKER.prlimit_args(),
            vec![
                "--cpu=2:3",
                "--as=402653184:402653184",
                "--fsize=262144:262144",
                "--nofile=128:128",
                "--core=0:0"
            ]
        );
    }
}
