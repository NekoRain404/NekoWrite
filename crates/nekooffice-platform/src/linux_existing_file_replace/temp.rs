//! Same-directory temporary old-copy and candidate files.
//!
//! Temp names are unique per pid/attempt/serial and created with
//! `O_CREAT|O_EXCL|O_NOFOLLOW|O_CLOEXEC`. Both files are forced to 0600
//! immediately via `fchmod` so umask values cannot weaken them; the candidate
//! only receives the old target's `mode & 0o777` after `fchown`. Cleanup
//! always proves dev/ino on both the fd and the path before unlinking.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::OwnedFd;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_storage::Fingerprint;
use nekooffice_storage::existing_file_replace::{
    ExistingFileReplaceOutcome as Outcome, MAX_EXISTING_FILE_REPLACE_BYTES,
};
use rustix::fs::{
    AtFlags, FileType, Mode, OFlags, fchmod, fchown, fstat, fsync, openat, renameat, statat,
    unlinkat,
};
use rustix::io::Errno;
use rustix::process::{Gid, Uid, geteuid};
use sha2::{Digest, Sha256};

use super::Env;
use super::mapping;
#[cfg(test)]
use super::open::XattrList;
#[cfg(test)]
use super::{HookPoint, RenameFault, XattrQuery};
use crate::linux_file_observation::{hex_encode, stat_signature};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TempKind {
    Old,
    New,
}

impl TempKind {
    fn prefix(self) -> &'static str {
        match self {
            Self::Old => ".nko-replace-old-",
            Self::New => ".nko-replace-new-",
        }
    }
}

pub(super) struct OldMetadata {
    pub(super) uid: u32,
    pub(super) gid: u32,
    pub(super) mode: u32,
}

pub(super) struct CandidateInfo {
    pub(super) dev: u64,
    pub(super) ino: u64,
    pub(super) uid: u32,
    pub(super) gid: u32,
    pub(super) mode: u32,
    pub(super) len: usize,
    pub(super) fingerprint: Fingerprint,
}

pub(super) struct TempGuard {
    pub(super) parent_fd: Rc<OwnedFd>,
    pub(super) name: String,
    file: File,
    pub(super) dev: u64,
    pub(super) ino: u64,
    auto_cleanup: bool,
    #[cfg(test)]
    fail_cleanup: bool,
}

impl TempGuard {
    pub(super) fn disarm(&mut self) {
        self.auto_cleanup = false;
    }

    pub(super) fn cleanup_by_identity(&mut self) -> bool {
        self.auto_cleanup = false;
        #[cfg(test)]
        if self.fail_cleanup {
            return false;
        }
        remove_verified(&self.parent_fd, &self.name, &self.file, self.dev, self.ino)
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if self.auto_cleanup {
            #[cfg(test)]
            if self.fail_cleanup {
                return;
            }
            let _ = remove_verified(&self.parent_fd, &self.name, &self.file, self.dev, self.ino);
        }
    }
}

pub(super) fn remove_verified(
    parent: &OwnedFd,
    name: &str,
    file: &File,
    dev: u64,
    ino: u64,
) -> bool {
    let Ok(fd_stat) = fstat(file) else {
        return false;
    };
    if fd_stat.st_dev != dev
        || fd_stat.st_ino != ino
        || FileType::from_raw_mode(fd_stat.st_mode) != FileType::RegularFile
    {
        return false;
    }
    let Ok(path_stat) = statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) else {
        return false;
    };
    if path_stat.st_dev != dev
        || path_stat.st_ino != ino
        || FileType::from_raw_mode(path_stat.st_mode) != FileType::RegularFile
    {
        return false;
    }
    unlinkat(parent, name, AtFlags::empty()).is_ok()
}

fn next_name(kind: TempKind, attempt: u64) -> String {
    static NEXT_SERIAL: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT_SERIAL.fetch_add(1, Ordering::Relaxed);
    format!(
        "{}{}-{}-{}",
        kind.prefix(),
        std::process::id(),
        attempt,
        serial
    )
}

fn create_error(kind: TempKind, error: Errno) -> Outcome {
    match kind {
        TempKind::Old => mapping::old_copy_error(error),
        TempKind::New => mapping::candidate_create_error(error),
    }
}

pub(super) fn create_temp(
    parent: &Rc<OwnedFd>,
    kind: TempKind,
    attempt: u64,
    env: &mut Env,
) -> Result<TempGuard, Outcome> {
    #[cfg(not(test))]
    let _ = env;
    let flags = OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    for _ in 0..32 {
        let name = next_name(kind, attempt);
        let created = {
            #[cfg(test)]
            {
                let injected = match kind {
                    TempKind::Old => env.fault(|faults| faults.old_create.take()),
                    TempKind::New => env.fault(|faults| faults.candidate_create.take()),
                };
                match injected {
                    Some(error) => Err(error),
                    None => openat(
                        parent.as_ref(),
                        name.as_str(),
                        flags,
                        Mode::RUSR | Mode::WUSR,
                    ),
                }
            }
            #[cfg(not(test))]
            {
                openat(
                    parent.as_ref(),
                    name.as_str(),
                    flags,
                    Mode::RUSR | Mode::WUSR,
                )
            }
        };
        let fd = match created {
            Ok(fd) => fd,
            Err(Errno::EXIST) => continue,
            Err(error) => return Err(create_error(kind, error)),
        };
        let file = File::from(fd);
        #[cfg(test)]
        {
            let injected = match kind {
                TempKind::Old => env.fault(|faults| faults.old_initial_fstat.take()),
                TempKind::New => env.fault(|faults| faults.candidate_initial_fstat.take()),
            };
            if let Some(error) = injected {
                // dev/ino is unproven, so this owned unique temp is left in
                // place rather than unlinked by name alone.
                return Err(mapping::temp_fstat_error(kind, error));
            }
        }
        let initial = match fstat(&file) {
            Ok(stat) => stat,
            // Cleanup requires dev/ino proof from this fd; without it the
            // just-created unique temp must be preserved, never unlinked by
            // name alone.
            Err(error) => return Err(mapping::temp_fstat_error(kind, error)),
        };
        let mut guard = TempGuard {
            parent_fd: Rc::clone(parent),
            name,
            file,
            dev: initial.st_dev,
            ino: initial.st_ino,
            auto_cleanup: true,
            #[cfg(test)]
            fail_cleanup: env.flag(|faults| faults.fail_temp_cleanup),
        };
        if let Err(error) = fchmod(&guard.file, Mode::from_raw_mode(0o600)) {
            let mapped = mapping::temp_fchmod_error(kind, error);
            guard.cleanup_by_identity();
            return Err(mapped);
        }
        let stat = match fstat(&guard.file) {
            Ok(stat) => stat,
            Err(error) => {
                let mapped = mapping::temp_fstat_error(kind, error);
                guard.cleanup_by_identity();
                return Err(mapped);
            }
        };
        if !fresh_temp_metadata_ok(&stat) || stat.st_dev != guard.dev || stat.st_ino != guard.ino {
            guard.cleanup_by_identity();
            return Err(match kind {
                TempKind::Old => Outcome::RecoveryFailed,
                TempKind::New => Outcome::StageFailed,
            });
        }
        return Ok(guard);
    }
    Err(create_error(kind, Errno::EXIST))
}

fn fresh_temp_metadata_ok(stat: &rustix::fs::Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
        && stat.st_nlink == 1
        && stat.st_uid == geteuid().as_raw()
        && (stat.st_mode & 0o7777) == 0o600
}

pub(super) fn write_old_copy(
    guard: &mut TempGuard,
    bytes: &[u8],
    expected: &Fingerprint,
    env: &mut Env,
) -> Result<(), Outcome> {
    #[cfg(not(test))]
    let _ = env;
    #[cfg(test)]
    if env.flag(|faults| faults.old_write) {
        return Err(Outcome::RecoveryFailed);
    }
    if guard.file.write_all(bytes).is_err() || guard.file.flush().is_err() {
        return Err(Outcome::RecoveryFailed);
    }
    #[cfg(test)]
    if let Some(error) = env.fault(|faults| faults.old_fsync.take()) {
        return Err(mapping::old_copy_error(error));
    }
    if fsync(&guard.file).is_err() {
        return Err(Outcome::RecoveryFailed);
    }
    let (length, fingerprint) =
        hash_fd_from_start(&mut guard.file).map_err(|()| Outcome::RecoveryFailed)?;
    if length != bytes.len() || &fingerprint != expected {
        return Err(Outcome::RecoveryFailed);
    }
    let stat = fstat(&guard.file).map_err(|error| {
        if matches!(error, Errno::ACCESS | Errno::PERM) {
            Outcome::PermissionDenied
        } else {
            Outcome::RecoveryFailed
        }
    })?;
    if !fresh_temp_metadata_ok(&stat)
        || stat.st_dev != guard.dev
        || stat.st_ino != guard.ino
        || stat.st_size != bytes.len() as i64
    {
        return Err(Outcome::RecoveryFailed);
    }
    check_fd_xattrs_empty(&guard.file, env, true)?;
    Ok(())
}

pub(super) fn prepare_candidate(
    guard: &mut TempGuard,
    bytes: &[u8],
    old: &OldMetadata,
    env: &mut Env,
) -> Result<CandidateInfo, Outcome> {
    #[cfg(test)]
    if env.flag(|faults| faults.candidate_write) {
        return Err(Outcome::StageFailed);
    }
    if guard.file.write_all(bytes).is_err() || guard.file.flush().is_err() {
        return Err(Outcome::StageFailed);
    }
    #[cfg(test)]
    if let Some(error) = env.fault(|faults| faults.candidate_fsync_first.take()) {
        return Err(mapping::temp_fsync_error(error));
    }
    if fsync(&guard.file).is_err() {
        return Err(Outcome::StageFailed);
    }

    #[cfg(test)]
    if let Some(error) = env.fault(|faults| faults.candidate_fchown.take()) {
        return Err(mapping::candidate_metadata_error(error));
    }
    if let Err(error) = fchown(
        &guard.file,
        Some(Uid::from_raw(old.uid)),
        Some(Gid::from_raw(old.gid)),
    ) {
        return Err(mapping::candidate_metadata_error(error));
    }
    let final_mode = old.mode & 0o777;
    #[cfg(test)]
    if let Some(error) = env.fault(|faults| faults.candidate_fchmod.take()) {
        return Err(mapping::candidate_metadata_error(error));
    }
    if let Err(error) = fchmod(&guard.file, Mode::from_raw_mode(final_mode)) {
        return Err(mapping::candidate_metadata_error(error));
    }
    #[cfg(test)]
    if let Some(error) = env.fault(|faults| faults.candidate_fsync_second.take()) {
        return Err(mapping::temp_fsync_error(error));
    }
    if fsync(&guard.file).is_err() {
        return Err(Outcome::StageFailed);
    }

    let stat = fstat(&guard.file).map_err(|error| match error {
        Errno::ACCESS | Errno::PERM => Outcome::PermissionDenied,
        _ => Outcome::StageFailed,
    })?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_nlink != 1
        || stat.st_size < 0
        || stat.st_size as usize != bytes.len()
        || stat.st_dev != guard.dev
        || stat.st_ino != guard.ino
    {
        return Err(Outcome::StageFailed);
    }
    if stat.st_uid != old.uid || stat.st_gid != old.gid || (stat.st_mode & 0o7777) != final_mode {
        return Err(Outcome::UnsafeMetadata);
    }
    check_fd_xattrs_empty(&guard.file, env, false)?;

    let before_signature = stat_signature(&stat);
    let (length, fingerprint) =
        hash_fd_from_start(&mut guard.file).map_err(|()| Outcome::StageFailed)?;
    #[cfg(test)]
    env.point(HookPoint::AfterCandidateHash);
    let expected = fingerprint_bytes(bytes);
    if length != bytes.len() || fingerprint != expected {
        return Err(Outcome::StageFailed);
    }
    let after = fstat(&guard.file).map_err(|_| Outcome::StageFailed)?;
    if FileType::from_raw_mode(after.st_mode) != FileType::RegularFile
        || after.st_dev != stat.st_dev
        || after.st_ino != stat.st_ino
        || after.st_nlink != 1
        || after.st_uid != stat.st_uid
        || after.st_gid != stat.st_gid
        || (after.st_mode & 0o7777) != (stat.st_mode & 0o7777)
        || after.st_size != stat.st_size
        || stat_signature(&after) != before_signature
    {
        return Err(Outcome::StageFailed);
    }
    Ok(CandidateInfo {
        dev: stat.st_dev,
        ino: stat.st_ino,
        uid: stat.st_uid,
        gid: stat.st_gid,
        mode: final_mode,
        len: length,
        fingerprint,
    })
}

fn check_fd_xattrs_empty(file: &File, env: &mut Env, old: bool) -> Result<(), Outcome> {
    #[cfg(not(test))]
    let _ = (env, old);
    let list = {
        #[cfg(test)]
        {
            let query = if old {
                env.fault(|faults| faults.old_xattr.take())
            } else {
                env.fault(|faults| faults.candidate_xattr.take())
            };
            match query {
                Some(XattrQuery::Error(error)) => return Err(mapping::xattr_error(error)),
                Some(XattrQuery::Names(raw)) => XattrList::from_raw(&raw),
                None => super::open::fd_xattr_list(file).map_err(mapping::xattr_error)?,
            }
        }
        #[cfg(not(test))]
        {
            super::open::fd_xattr_list(file).map_err(mapping::xattr_error)?
        }
    };
    if !list.is_empty() {
        return Err(Outcome::UnsafeMetadata);
    }
    Ok(())
}

pub(super) fn fsync_parent_pre(parent: &OwnedFd, env: &mut Env) -> Result<(), Errno> {
    #[cfg(not(test))]
    let _ = env;
    #[cfg(test)]
    if let Some(error) = env.fault(|faults| faults.pre_publish_fsync.take()) {
        return Err(error);
    }
    fsync(parent)
}

pub(super) fn fsync_parent_post(parent: &OwnedFd, env: &mut Env) -> Result<(), Errno> {
    #[cfg(not(test))]
    let _ = env;
    #[cfg(test)]
    if let Some(error) = env.fault(|faults| faults.post_publish_fsync.take()) {
        return Err(error);
    }
    fsync(parent)
}

pub(super) fn rename_candidate(
    parent: &OwnedFd,
    new_name: &str,
    leaf: &str,
    env: &mut Env,
) -> Result<(), Errno> {
    #[cfg(not(test))]
    let _ = env;
    #[cfg(test)]
    if let Some(fault) = env.fault(|faults| faults.rename_fault.take()) {
        return match fault {
            RenameFault::Unapplied(error) => Err(error),
            RenameFault::Applied(error) => {
                renameat(parent, new_name, parent, leaf)?;
                Err(error)
            }
            RenameFault::RemovedTarget(error) => {
                let _ = unlinkat(parent, leaf, AtFlags::empty());
                Err(error)
            }
        };
    }
    renameat(parent, new_name, parent, leaf)
}

/// Unlink the old copy after a confirmed replacement. This is the final
/// action of the transaction: once called, the outcome is locked to
/// `Replaced`, whether unlink succeeds or leaves residue.
pub(super) fn unlink_old_after_success(guard: Option<&mut TempGuard>, env: &mut Env) {
    #[cfg(not(test))]
    let _ = env;
    if let Some(guard) = guard {
        #[cfg(test)]
        {
            if !env.flag(|faults| faults.fail_old_unlink) {
                let _ = guard.cleanup_by_identity();
            }
        }
        #[cfg(not(test))]
        {
            let _ = guard.cleanup_by_identity();
        }
    }
    #[cfg(test)]
    if let Some(cancel) = env.fault(|faults| faults.cancel_after_old_unlink.take()) {
        cancel.cancel();
    }
}

pub(super) fn hash_fd_from_start(file: &mut File) -> Result<(usize, Fingerprint), ()> {
    file.seek(SeekFrom::Start(0)).map_err(|_| ())?;
    let mut hasher = Sha256::new();
    let mut total = 0usize;
    let mut buffer = [0u8; 8192];
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(()),
        };
        total = total.checked_add(read).ok_or(())?;
        if total > MAX_EXISTING_FILE_REPLACE_BYTES {
            return Err(());
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    Ok((total, Fingerprint(hex_encode(digest.as_slice()))))
}

pub(super) fn fingerprint_bytes(bytes: &[u8]) -> Fingerprint {
    let digest = Sha256::digest(bytes);
    Fingerprint(hex_encode(digest.as_slice()))
}
