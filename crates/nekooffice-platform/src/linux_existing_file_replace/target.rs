//! Bounded, no-follow target inspection and post-publish verification.
//!
//! Every read is bounded to the 8 MiB replacement limit and proves the path
//! identity and fstat signature stayed stable across the read. Metadata gates
//! refuse anything that is not a single-link regular file owned by the caller
//! with no special or group/other write bits and no xattrs/ACL.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::fd::OwnedFd;

use nekooffice_storage::Fingerprint;
use nekooffice_storage::existing_file_replace::{
    ExistingFileReplaceOutcome as Outcome, MAX_EXISTING_FILE_REPLACE_BYTES,
};
use nekooffice_storage::selected_file::CreatedFileBaseline;
use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat, fstat, openat, statat};
use rustix::io::Errno;
use rustix::process::geteuid;
use sha2::{Digest, Sha256};

use super::Env;
use super::mapping;
#[cfg(test)]
use super::open::XattrList;
use super::temp::CandidateInfo;
#[cfg(test)]
use super::{HookPoint, TargetPhase, XattrQuery};
use crate::linux_file_observation::{hex_encode, stat_signature, target_identity};

pub(super) struct RawTarget {
    pub(super) _file: File,
    pub(super) stat: Stat,
    pub(super) fingerprint: Fingerprint,
    pub(super) bytes: Option<Vec<u8>>,
}

pub(super) struct PostTarget {
    pub(super) stat: Stat,
    pub(super) fingerprint: Fingerprint,
}

pub(super) enum RenameRecheck {
    NotPublished,
    Candidate,
    Unknown,
}

fn compare_baseline(raw: &RawTarget, baseline: &CreatedFileBaseline) -> Result<(), Outcome> {
    if target_identity(&raw.stat) != *baseline.identity() || &raw.fingerprint != baseline.content()
    {
        return Err(Outcome::Changed);
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn verify_with_baseline(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    baseline: &CreatedFileBaseline,
    phase: TargetPhase,
    env: &mut Env,
) -> Result<(), Outcome> {
    let raw = read_raw_target(parent_fd, leaf, raw_path, parent_dev, phase, false, env)?;
    compare_baseline(&raw, baseline)
}

#[cfg(not(test))]
pub(super) fn verify_with_baseline(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    baseline: &CreatedFileBaseline,
    env: &mut Env,
) -> Result<(), Outcome> {
    let raw = read_raw_target(parent_fd, leaf, raw_path, parent_dev, false, env)?;
    compare_baseline(&raw, baseline)
}

pub(super) fn read_initial_bytes(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    baseline: &CreatedFileBaseline,
    env: &mut Env,
) -> Result<RawTarget, Outcome> {
    let raw = {
        #[cfg(test)]
        {
            read_raw_target(
                parent_fd,
                leaf,
                raw_path,
                parent_dev,
                TargetPhase::Initial,
                true,
                env,
            )?
        }
        #[cfg(not(test))]
        {
            read_raw_target(parent_fd, leaf, raw_path, parent_dev, true, env)?
        }
    };
    compare_baseline(&raw, baseline)?;
    Ok(raw)
}

fn verify_rechecked_baseline(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    baseline: &CreatedFileBaseline,
    env: &mut Env,
) -> Result<(), Outcome> {
    #[cfg(test)]
    {
        verify_with_baseline(
            parent_fd,
            leaf,
            raw_path,
            parent_dev,
            baseline,
            TargetPhase::Recheck,
            env,
        )
    }
    #[cfg(not(test))]
    {
        verify_with_baseline(parent_fd, leaf, raw_path, parent_dev, baseline, env)
    }
}

fn read_rechecked(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    env: &mut Env,
) -> Result<RawTarget, Outcome> {
    #[cfg(test)]
    {
        read_raw_target(
            parent_fd,
            leaf,
            raw_path,
            parent_dev,
            TargetPhase::Recheck,
            false,
            env,
        )
    }
    #[cfg(not(test))]
    {
        read_raw_target(parent_fd, leaf, raw_path, parent_dev, false, env)
    }
}

pub(super) fn classify_after_rename_error(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    baseline: &CreatedFileBaseline,
    candidate: &CandidateInfo,
    env: &mut Env,
) -> RenameRecheck {
    match verify_rechecked_baseline(parent_fd, leaf, raw_path, parent_dev, baseline, env) {
        Ok(_) => return RenameRecheck::NotPublished,
        Err(Outcome::Changed) => {}
        Err(_) => return RenameRecheck::Unknown,
    }
    match read_rechecked(parent_fd, leaf, raw_path, parent_dev, env) {
        Ok(raw) => {
            let stat = &raw.stat;
            let matches = stat.st_dev == candidate.dev
                && stat.st_ino == candidate.ino
                && stat.st_nlink == 1
                && stat.st_uid == candidate.uid
                && stat.st_gid == candidate.gid
                && (stat.st_mode & 0o7777) == candidate.mode
                && stat.st_size == candidate.len as i64
                && raw.fingerprint == candidate.fingerprint;
            if matches {
                RenameRecheck::Candidate
            } else {
                RenameRecheck::Unknown
            }
        }
        Err(_) => RenameRecheck::Unknown,
    }
}

pub(super) fn verify_post_publish(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    candidate: &CandidateInfo,
    env: &mut Env,
) -> Result<PostTarget, Outcome> {
    let raw = {
        #[cfg(test)]
        {
            read_raw_target(
                parent_fd,
                leaf,
                raw_path,
                parent_dev,
                TargetPhase::Post,
                false,
                env,
            )?
        }
        #[cfg(not(test))]
        {
            read_raw_target(parent_fd, leaf, raw_path, parent_dev, false, env)?
        }
    };
    let stat = &raw.stat;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_nlink != 1
        || stat.st_dev != parent_dev
        || stat.st_dev != candidate.dev
        || stat.st_ino != candidate.ino
        || stat.st_uid != candidate.uid
        || stat.st_gid != candidate.gid
        || (stat.st_mode & 0o7777) != candidate.mode
        || stat.st_size != candidate.len as i64
        || raw.fingerprint != candidate.fingerprint
    {
        return Err(Outcome::Unknown);
    }
    Ok(PostTarget {
        stat: raw.stat,
        fingerprint: raw.fingerprint,
    })
}

macro_rules! read_raw_inner {
    ($parent_fd:expr, $leaf:expr, $raw_path:expr, $parent_dev:expr, $capture_bytes:expr, $phase:expr, $env:expr) => {{
        #[cfg(test)]
        if let Some(error) = $env.target_stat_fault($phase) {
            return Err(mapping::leaf_stat_error(error));
        }
        let path_stat = match statat($parent_fd, $leaf, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => stat,
            Err(error) => return Err(mapping::leaf_stat_error(error)),
        };
        if FileType::from_raw_mode(path_stat.st_mode) == FileType::Symlink {
            return Err(Outcome::UnsafePath);
        }
        if metadata_unsafe(&path_stat) {
            return Err(Outcome::Unsafe);
        }
        if size_out_of_bounds(&path_stat) {
            return Err(Outcome::Changed);
        }

        #[cfg(test)]
        if let Some(error) = $env.target_open_fault($phase) {
            return Err(mapping::leaf_open_error(error));
        }
        let fd = match openat(
            $parent_fd,
            $leaf,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(error) => return Err(mapping::leaf_open_error(error)),
        };
        let mut file = File::from(fd);
        #[cfg(test)]
        if let Some(error) = $env.target_fstat_fault($phase) {
            return Err(mapping::target_fstat_error(error));
        }
        let opened = match fstat(&file) {
            Ok(stat) => stat,
            Err(error) => return Err(mapping::target_fstat_error(error)),
        };
        if metadata_unsafe(&opened) {
            return Err(Outcome::Unsafe);
        }
        if size_out_of_bounds(&opened) {
            return Err(Outcome::Changed);
        }
        if opened.st_dev != path_stat.st_dev
            || opened.st_ino != path_stat.st_ino
            || opened.st_dev != $parent_dev
        {
            return Err(Outcome::Changed);
        }

        let fd_xattrs = {
            #[cfg(test)]
            {
                if let Some(query) = $env.target_xattr_fault($phase, false) {
                    match query {
                        XattrQuery::Error(error) => return Err(mapping::xattr_error(error)),
                        XattrQuery::Names(raw) => XattrList::from_raw(&raw),
                    }
                } else {
                    super::open::fd_xattr_list(&file).map_err(mapping::xattr_error)?
                }
            }
            #[cfg(not(test))]
            {
                super::open::fd_xattr_list(&file).map_err(mapping::xattr_error)?
            }
        };
        if !fd_xattrs.is_empty() {
            return Err(Outcome::UnsafeMetadata);
        }
        let path_xattrs = {
            #[cfg(test)]
            {
                if let Some(query) = $env.target_xattr_fault($phase, true) {
                    match query {
                        XattrQuery::Error(error) => return Err(mapping::xattr_error(error)),
                        XattrQuery::Names(raw) => XattrList::from_raw(&raw),
                    }
                } else {
                    super::open::path_xattr_list($raw_path).map_err(mapping::xattr_error)?
                }
            }
            #[cfg(not(test))]
            {
                super::open::path_xattr_list($raw_path).map_err(mapping::xattr_error)?
            }
        };
        if !path_xattrs.is_empty() {
            return Err(Outcome::UnsafeMetadata);
        }

        #[cfg(test)]
        if $phase == TargetPhase::Post {
            $env.point(HookPoint::AfterPostTargetOpen);
        }
        #[cfg(test)]
        if $env.target_read_fault($phase) {
            return Err(Outcome::Failed);
        }
        let before_signature = stat_signature(&opened);
        let (length, fingerprint, bytes) = read_bounded(&mut file, $capture_bytes)?;
        #[cfg(test)]
        if $phase == TargetPhase::Post {
            $env.point(HookPoint::AfterPostTargetRead);
        }
        let after = match fstat(&file) {
            Ok(stat) => stat,
            Err(error) => return Err(mapping::target_fstat_error(error)),
        };
        if metadata_unsafe(&after) {
            return Err(Outcome::Unsafe);
        }
        if size_out_of_bounds(&after) {
            return Err(Outcome::Changed);
        }
        if after.st_dev != opened.st_dev
            || after.st_ino != opened.st_ino
            || stat_signature(&after) != before_signature
            || after.st_size != length as i64
        {
            return Err(Outcome::Changed);
        }
        let post_path = match statat($parent_fd, $leaf, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => stat,
            Err(Errno::NOENT) => return Err(Outcome::Changed),
            Err(error) => return Err(mapping::leaf_stat_error(error)),
        };
        if FileType::from_raw_mode(post_path.st_mode) == FileType::Symlink {
            return Err(Outcome::UnsafePath);
        }
        if metadata_unsafe(&post_path) {
            return Err(Outcome::Unsafe);
        }
        if post_path.st_dev != after.st_dev
            || post_path.st_ino != after.st_ino
            || stat_signature(&post_path) != stat_signature(&after)
        {
            return Err(Outcome::Changed);
        }
        Ok(RawTarget {
            _file: file,
            stat: after,
            fingerprint,
            bytes,
        })
    }};
}

#[cfg(test)]
fn read_raw_target(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    phase: TargetPhase,
    capture_bytes: bool,
    env: &mut Env,
) -> Result<RawTarget, Outcome> {
    read_raw_inner!(
        parent_fd,
        leaf,
        raw_path,
        parent_dev,
        capture_bytes,
        phase,
        env
    )
}

#[cfg(not(test))]
fn read_raw_target(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    capture_bytes: bool,
    env: &mut Env,
) -> Result<RawTarget, Outcome> {
    let _ = env;
    read_raw_inner!(parent_fd, leaf, raw_path, parent_dev, capture_bytes, (), ())
}

fn metadata_unsafe(stat: &Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_nlink != 1
        || stat.st_uid != geteuid().as_raw()
        || (stat.st_mode & 0o7000) != 0
        || (stat.st_mode & 0o022) != 0
}

fn size_out_of_bounds(stat: &Stat) -> bool {
    stat.st_size < 0 || stat.st_size as u64 > MAX_EXISTING_FILE_REPLACE_BYTES as u64
}

fn read_bounded(
    file: &mut File,
    capture_bytes: bool,
) -> Result<(usize, Fingerprint, Option<Vec<u8>>), Outcome> {
    file.seek(SeekFrom::Start(0)).map_err(|_| Outcome::Failed)?;
    let mut hasher = Sha256::new();
    let mut total = 0usize;
    let mut captured = capture_bytes.then(Vec::new);
    let mut buffer = [0u8; 8192];
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Outcome::Failed),
        };
        total = total.checked_add(read).ok_or(Outcome::Changed)?;
        if total > MAX_EXISTING_FILE_REPLACE_BYTES {
            return Err(Outcome::Changed);
        }
        hasher.update(&buffer[..read]);
        if let Some(bytes) = captured.as_mut() {
            bytes.extend_from_slice(&buffer[..read]);
        }
    }
    let digest = hasher.finalize();
    let fingerprint = Fingerprint(hex_encode(digest.as_slice()));
    Ok((total, fingerprint, captured))
}

pub(super) fn target_identity_of(stat: &Stat) -> nekooffice_storage::TargetIdentity {
    target_identity(stat)
}
