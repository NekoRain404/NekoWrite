//! Linux create-only file commit adapter (NKO-119 slice).
//!
//! The caller supplies one already-authorized directory handle (`File` or
//! `OwnedFd`); that handle is consumed as the sole authorization object and
//! every operation stays relative to it. No path is stored or resolved again,
//! so later path renames or replacements cannot redirect a commit and are not
//! revalidated by this adapter. Caller authorization is outside this slice.
//!
//! Concrete commits use an anonymous `O_TMPFILE` in that directory and
//! `linkat(AT_EMPTY_PATH)`, so there is no named temporary file to collide
//! with or clean by name; an unsupported directory filesystem fails closed
//! before touching the target. Only create-only commits from an `Absent`
//! baseline are supported: `Existing` is refused with `UnsafeReplace`, and
//! no lease provider exists so any `Some(LeaseId)` fails closed. `AttemptId`
//! must be unique per attempt per the storage contract; reusing an id after a
//! staged/published attempt is unsupported and fails closed.
//!
//! Linux only: `lib.rs` rejects other targets instead of exposing a
//! placeholder adapter.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
#[cfg(test)]
use std::os::fd::AsRawFd;
use std::os::fd::OwnedFd;

use nekooffice_storage::{
    AttemptId, Baseline, Candidate, CommitPort, Fingerprint, InspectOutcome, LeaseObservation,
    PublishGuard, PublishOutcome, ReadBackOutcome, RefusalReason, StageOutcome, Staged,
    SyncOutcome, TargetIdentity, TargetObservation,
};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat, fstat, fsync, linkat, openat, statat};
use rustix::io::Errno;
use sha2::{Digest, Sha256};

const MAX_NAME_BYTES: usize = 255;

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HookPoint {
    BeforeTargetOpen,
    AfterTargetHash,
    AfterStageHash,
    AfterPublishLink,
}

/// Failure to bind the authorized directory handle or validate the file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxFileCommitError {
    /// The target name is not one valid, non-special path component.
    InvalidFileName,
    /// The caller-provided handle is not an open directory.
    DirectoryUnavailable,
}

impl fmt::Display for LinuxFileCommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFileName => write!(f, "file name must be one valid path component"),
            Self::DirectoryUnavailable => {
                write!(f, "authorized directory handle is not an open directory")
            }
        }
    }
}

impl std::error::Error for LinuxFileCommitError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PublishState {
    Staged,
    Published,
    Synced,
    Unknown,
    Reconciling,
}

#[derive(Debug)]
struct StagedRecord {
    file: Option<File>,
    dev: u64,
    ino: u64,
    fingerprint: Fingerprint,
    signature: String,
    state: PublishState,
}

/// Real Linux [`CommitPort`] bound to one caller-authorized directory handle.
pub struct LinuxFileCommitPort {
    dir_fd: OwnedFd,
    file_name: String,
    records: HashMap<AttemptId, StagedRecord>,
    #[cfg(test)]
    fail_stage_after_create: bool,
    #[cfg(test)]
    hook: Option<Box<dyn FnMut(HookPoint, i32) + Send>>,
}

impl LinuxFileCommitPort {
    /// Bind the port to one caller-authorized directory handle and one target
    /// file name. The handle is consumed and is the sole authorization object;
    /// a non-directory handle is rejected.
    pub fn from_directory(
        directory: impl Into<OwnedFd>,
        file_name: &str,
    ) -> Result<Self, LinuxFileCommitError> {
        validate_file_name(file_name)?;
        let dir_fd = directory.into();
        let stat = fstat(&dir_fd).map_err(|_| LinuxFileCommitError::DirectoryUnavailable)?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
            return Err(LinuxFileCommitError::DirectoryUnavailable);
        }
        Ok(Self {
            dir_fd,
            file_name: file_name.to_owned(),
            records: HashMap::new(),
            #[cfg(test)]
            fail_stage_after_create: false,
            #[cfg(test)]
            hook: None,
        })
    }

    #[cfg(test)]
    fn run_hook(&mut self, point: HookPoint, fd: i32) {
        if let Some(hook) = self.hook.as_mut() {
            hook(point, fd);
        }
    }

    fn stat_target(&self) -> Result<Option<Stat>, ()> {
        match statat(
            &self.dir_fd,
            self.file_name.as_str(),
            AtFlags::SYMLINK_NOFOLLOW,
        ) {
            Ok(stat) => Ok(Some(stat)),
            Err(Errno::NOENT) => Ok(None),
            Err(_) => Err(()),
        }
    }

    // Opening with O_NONBLOCK|O_NOCTTY avoids blocking if a regular target is
    // swapped for a FIFO between statat and open; fstat rejects non-regular
    // types and identity mismatches before any byte is read.
    fn open_target(&mut self) -> Result<Option<(File, Stat)>, ()> {
        let Some(path_stat) = self.stat_target()? else {
            return Ok(None);
        };
        if FileType::from_raw_mode(path_stat.st_mode) != FileType::RegularFile {
            return Err(());
        }
        #[cfg(test)]
        self.run_hook(HookPoint::BeforeTargetOpen, -1);
        let fd = openat(
            &self.dir_fd,
            self.file_name.as_str(),
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| ())?;
        let opened = fstat(&fd).map_err(|_| ())?;
        if FileType::from_raw_mode(opened.st_mode) != FileType::RegularFile
            || opened.st_dev != path_stat.st_dev
            || opened.st_ino != path_stat.st_ino
        {
            return Err(());
        }
        Ok(Some((File::from(fd), opened)))
    }

    // Hash on an opened fd, then prove the same fd metadata and the dirfd
    // name still resolve to that inode before returning the snapshot.
    fn snapshot_target(&mut self) -> Result<Option<(Stat, Fingerprint)>, ()> {
        let Some((mut file, start_stat)) = self.open_target()? else {
            return Ok(None);
        };
        let start_signature = stat_signature(&start_stat);
        let fingerprint = hash_file(&mut file)?;
        #[cfg(test)]
        self.run_hook(HookPoint::AfterTargetHash, -1);
        let end_stat = fstat(&file).map_err(|_| ())?;
        if FileType::from_raw_mode(end_stat.st_mode) != FileType::RegularFile
            || stat_signature(&end_stat) != start_signature
        {
            return Err(());
        }
        let Some(path_stat) = self.stat_target()? else {
            return Err(());
        };
        if FileType::from_raw_mode(path_stat.st_mode) != FileType::RegularFile
            || path_stat.st_dev != start_stat.st_dev
            || path_stat.st_ino != start_stat.st_ino
            || stat_signature(&path_stat) != start_signature
        {
            return Err(());
        }
        Ok(Some((start_stat, fingerprint)))
    }

    fn mark_reconciling(&mut self, attempt: &AttemptId) {
        if let Some(record) = self.records.get_mut(attempt) {
            record.state = PublishState::Reconciling;
        }
    }

    // The ordinary read-back after SyncConfirmed must observe the exact
    // published inode; a third-party inode with the same bytes is not the
    // durable publication, so it fails and moves to content reconciliation.
    fn read_back_synced(&mut self, attempt: &AttemptId) -> ReadBackOutcome {
        let Some(record) = self.records.get(attempt) else {
            return self.read_back_content();
        };
        let expected_dev = record.dev;
        let expected_ino = record.ino;
        let expected_fingerprint = record.fingerprint.clone();
        match self.snapshot_target() {
            Ok(Some((stat, fingerprint)))
                if stat.st_dev == expected_dev
                    && stat.st_ino == expected_ino
                    && fingerprint == expected_fingerprint =>
            {
                let _ = self.records.remove(attempt);
                ReadBackOutcome::Observed(TargetObservation::Present(
                    target_identity(&stat),
                    fingerprint,
                ))
            }
            _ => {
                self.mark_reconciling(attempt);
                ReadBackOutcome::Failed
            }
        }
    }

    // Unknown/sync-failed/bound-readback-failed attempts reconcile by
    // content, not by published inode; release the record only after a
    // conclusive observation so a failed read-back stays retryable.
    fn read_back_content_and_release(&mut self, attempt: &AttemptId) -> ReadBackOutcome {
        let outcome = self.read_back_content();
        if matches!(outcome, ReadBackOutcome::Observed(_)) {
            let _ = self.records.remove(attempt);
        }
        outcome
    }

    fn read_back_content(&mut self) -> ReadBackOutcome {
        match self.snapshot_target() {
            Ok(Some((stat, fingerprint))) => ReadBackOutcome::Observed(TargetObservation::Present(
                target_identity(&stat),
                fingerprint,
            )),
            Ok(None) => ReadBackOutcome::Observed(TargetObservation::Absent),
            Err(()) => ReadBackOutcome::Failed,
        }
    }

    fn publish_for(&mut self, attempt: &AttemptId, guard: &PublishGuard) -> PublishOutcome {
        let Some(mut record) = self.records.remove(attempt) else {
            return PublishOutcome::Refused(RefusalReason::CandidateRejected);
        };
        match record.state {
            PublishState::Published
            | PublishState::Synced
            | PublishState::Unknown
            | PublishState::Reconciling => {
                self.records.insert(attempt.clone(), record);
                return PublishOutcome::Unknown;
            }
            PublishState::Staged => {}
        }
        if matches!(&guard.baseline, Baseline::Existing(_, _)) {
            return PublishOutcome::Refused(RefusalReason::UnsafeReplace);
        }
        if guard.lease.is_some() {
            return PublishOutcome::Refused(RefusalReason::LeaseLost);
        }
        match self.stat_target() {
            Ok(Some(_)) => return PublishOutcome::Refused(RefusalReason::AlreadyExists),
            Ok(None) => {}
            Err(()) => return PublishOutcome::Refused(RefusalReason::TargetUnreadable),
        }
        let Some(mut file) = record.file.take() else {
            return PublishOutcome::Refused(RefusalReason::CandidateRejected);
        };
        let Ok(staged_stat) = fstat(&file) else {
            return PublishOutcome::Refused(RefusalReason::PersistenceFailed);
        };
        if FileType::from_raw_mode(staged_stat.st_mode) != FileType::RegularFile
            || staged_stat.st_dev != record.dev
            || staged_stat.st_ino != record.ino
            || stat_signature(&staged_stat) != record.signature
        {
            return PublishOutcome::Refused(RefusalReason::CandidateRejected);
        }
        let Ok(seen) = hash_file(&mut file) else {
            return PublishOutcome::Refused(RefusalReason::PersistenceFailed);
        };
        let Ok(after_hash) = fstat(&file) else {
            return PublishOutcome::Refused(RefusalReason::PersistenceFailed);
        };
        if stat_signature(&after_hash) != record.signature || seen != record.fingerprint {
            return PublishOutcome::Refused(RefusalReason::CandidateRejected);
        }
        // linkat with AT_EMPTY_PATH links this anonymous inode atomically and
        // fails with EEXIST rather than replacing a concurrent third party.
        match linkat(
            &file,
            "",
            &self.dir_fd,
            self.file_name.as_str(),
            AtFlags::EMPTY_PATH,
        ) {
            Ok(()) => {
                #[cfg(test)]
                self.run_hook(HookPoint::AfterPublishLink, -1);
                // The target exists now. Any verification failure must be
                // Unknown (reconcile), never Refused with a false claim that
                // nothing was published.
                let verified = match self.snapshot_target() {
                    Ok(Some((target_stat, target_fp))) => {
                        target_stat.st_dev == record.dev
                            && target_stat.st_ino == record.ino
                            && target_fp == record.fingerprint
                    }
                    _ => false,
                };
                record.file = None;
                if verified {
                    record.state = PublishState::Published;
                    self.records.insert(attempt.clone(), record);
                    PublishOutcome::Published
                } else {
                    record.state = PublishState::Unknown;
                    self.records.insert(attempt.clone(), record);
                    PublishOutcome::Unknown
                }
            }
            Err(Errno::EXIST) => PublishOutcome::Refused(RefusalReason::AlreadyExists),
            Err(_) => PublishOutcome::Refused(RefusalReason::PersistenceFailed),
        }
    }
}

impl CommitPort for LinuxFileCommitPort {
    fn stage(&mut self, attempt: &AttemptId, candidate: &Candidate) -> StageOutcome {
        if self.records.contains_key(attempt) {
            return StageOutcome::Failed(RefusalReason::CandidateRejected);
        }
        let fd = match openat(
            &self.dir_fd,
            ".",
            OFlags::RDWR | OFlags::TMPFILE | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        ) {
            Ok(fd) => fd,
            Err(_) => return StageOutcome::Failed(RefusalReason::PersistenceFailed),
        };
        let mut file = File::from(fd);
        let Ok(opened) = fstat(&file) else {
            return StageOutcome::Failed(RefusalReason::PersistenceFailed);
        };
        if FileType::from_raw_mode(opened.st_mode) != FileType::RegularFile {
            return StageOutcome::Failed(RefusalReason::PersistenceFailed);
        }
        #[cfg(test)]
        if self.fail_stage_after_create {
            return StageOutcome::Failed(RefusalReason::PersistenceFailed);
        }
        let Ok((fingerprint, written_stat)) = write_and_verify_candidate(&mut file, &candidate.0)
        else {
            return StageOutcome::Failed(RefusalReason::PersistenceFailed);
        };
        let signature = stat_signature(&written_stat);
        let dev = written_stat.st_dev;
        let ino = written_stat.st_ino;
        #[cfg(test)]
        self.run_hook(HookPoint::AfterStageHash, file.as_raw_fd());
        let Ok(after_hash) = fstat(&file) else {
            return StageOutcome::Failed(RefusalReason::PersistenceFailed);
        };
        if FileType::from_raw_mode(after_hash.st_mode) != FileType::RegularFile
            || after_hash.st_dev != dev
            || after_hash.st_ino != ino
            || stat_signature(&after_hash) != signature
        {
            return StageOutcome::Failed(RefusalReason::PersistenceFailed);
        }
        self.records.insert(
            attempt.clone(),
            StagedRecord {
                file: Some(file),
                dev,
                ino,
                fingerprint: fingerprint.clone(),
                signature,
                state: PublishState::Staged,
            },
        );
        StageOutcome::Persisted(fingerprint)
    }

    fn inspect(&mut self, _attempt: &AttemptId) -> InspectOutcome {
        // No lease provider exists in this slice; reporting `None` makes the
        // policy fail closed for any requested `Some(LeaseId)`.
        match self.snapshot_target() {
            Ok(Some((stat, fingerprint))) => InspectOutcome::Observed(
                TargetObservation::Present(target_identity(&stat), fingerprint),
                LeaseObservation::None,
            ),
            Ok(None) => InspectOutcome::Observed(TargetObservation::Absent, LeaseObservation::None),
            Err(()) => InspectOutcome::Failed,
        }
    }

    fn publish(
        &mut self,
        attempt: &AttemptId,
        staged: Staged,
        guard: &PublishGuard,
    ) -> PublishOutcome {
        if self
            .records
            .get(attempt)
            .is_some_and(|record| record.state != PublishState::Staged)
        {
            return PublishOutcome::Unknown;
        }
        if staged.attempt() != attempt {
            return PublishOutcome::Refused(RefusalReason::CandidateRejected);
        }
        self.publish_for(attempt, guard)
    }

    fn sync_after_publish(&mut self, attempt: &AttemptId) -> SyncOutcome {
        let Some(record) = self.records.get(attempt) else {
            return SyncOutcome::Failed;
        };
        if !matches!(record.state, PublishState::Published | PublishState::Synced) {
            return SyncOutcome::Failed;
        }
        let expected = record.fingerprint.clone();
        let dev = record.dev;
        let ino = record.ino;
        if fsync(&self.dir_fd).is_err() {
            self.mark_reconciling(attempt);
            return SyncOutcome::Failed;
        }
        match self.snapshot_target() {
            Ok(Some((stat, fingerprint)))
                if stat.st_dev == dev && stat.st_ino == ino && fingerprint == expected =>
            {
                if let Some(record) = self.records.get_mut(attempt) {
                    record.state = PublishState::Synced;
                }
                SyncOutcome::Confirmed
            }
            _ => {
                self.mark_reconciling(attempt);
                SyncOutcome::Failed
            }
        }
    }

    fn read_back(&mut self, attempt: &AttemptId) -> ReadBackOutcome {
        match self.records.get(attempt).map(|record| record.state) {
            Some(PublishState::Synced) => self.read_back_synced(attempt),
            Some(PublishState::Published | PublishState::Unknown | PublishState::Reconciling) => {
                self.read_back_content_and_release(attempt)
            }
            _ => self.read_back_content(),
        }
    }

    fn discard(&mut self, attempt: &AttemptId, staged: Staged) {
        if staged.attempt() != attempt {
            return;
        }
        // Dropping the record drops the anonymous staged fd (if still staged);
        // the target is never touched and no directory entry is removed.
        let _ = self.records.remove(attempt);
    }
}

fn validate_file_name(file_name: &str) -> Result<(), LinuxFileCommitError> {
    let bytes = file_name.as_bytes();
    if bytes.is_empty()
        || file_name == "."
        || file_name == ".."
        || bytes.len() > MAX_NAME_BYTES
        || bytes.contains(&b'/')
        || bytes.contains(&0)
    {
        return Err(LinuxFileCommitError::InvalidFileName);
    }
    Ok(())
}

fn write_and_verify_candidate(
    file: &mut File,
    candidate: &[u8],
) -> Result<(Fingerprint, Stat), ()> {
    file.write_all(candidate).map_err(|_| ())?;
    file.flush().map_err(|_| ())?;
    fsync(&*file).map_err(|_| ())?;
    let written_stat = fstat(&*file).map_err(|_| ())?;
    if FileType::from_raw_mode(written_stat.st_mode) != FileType::RegularFile {
        return Err(());
    }
    file.seek(SeekFrom::Start(0)).map_err(|_| ())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    let mut offset = 0usize;
    loop {
        let read = file.read(&mut buffer).map_err(|_| ())?;
        if read == 0 {
            break;
        }
        let Some(expected) = candidate.get(offset..offset + read) else {
            return Err(());
        };
        if expected != &buffer[..read] {
            return Err(());
        }
        hasher.update(&buffer[..read]);
        offset += read;
    }
    if offset != candidate.len() {
        return Err(());
    }
    Ok((
        Fingerprint(hex_encode(hasher.finalize().as_slice())),
        written_stat,
    ))
}

fn hash_file(file: &mut File) -> Result<Fingerprint, ()> {
    file.seek(SeekFrom::Start(0)).map_err(|_| ())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = file.read(&mut buffer).map_err(|_| ())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(Fingerprint(hex_encode(hasher.finalize().as_slice())))
}

fn stat_signature(stat: &Stat) -> String {
    format!(
        "{dev}:{ino}:{mode}:{size}:{mtime}.{mtime_nsec:09}:{ctime}.{ctime_nsec:09}",
        dev = stat.st_dev,
        ino = stat.st_ino,
        mode = stat.st_mode,
        size = stat.st_size,
        mtime = stat.st_mtime,
        mtime_nsec = stat.st_mtime_nsec,
        ctime = stat.st_ctime,
        ctime_nsec = stat.st_ctime_nsec,
    )
}

fn target_identity(stat: &Stat) -> TargetIdentity {
    TargetIdentity(format!("linux:{}", stat_signature(stat)))
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
#[path = "linux_file_commit_tests.rs"]
mod tests;
