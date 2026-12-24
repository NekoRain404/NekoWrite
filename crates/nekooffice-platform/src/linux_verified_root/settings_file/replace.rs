//! Settings-specific create-only and atomic-replace transactions. Both stay
//! relative to the bound root fd; the old create-only file commit adapter is
//! intentionally not modified or reused for replacement.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::OwnedFd;

use nekooffice_storage::settings::{
    SettingsBytes, SettingsCancelFlag, SettingsFileBaseline, SettingsFileRefusal,
    SettingsRootEpoch, SettingsWriteOutcome,
};
use rustix::fs::{
    AtFlags, FileType, Mode, OFlags, fchmod, fstat, fsync, linkat, openat, renameat, statat,
    unlinkat,
};
use rustix::io::Errno;
use rustix::process::geteuid;

use super::read::{InspectedTarget, inspect_target, safe_metadata};
use super::{
    MAX_SETTINGS_BYTES, SETTINGS_LEAF, SettingsPoint, SettingsPortImpl, baseline_from_stat,
    next_settings_temp_name, sha256_bytes,
};

pub(super) fn create_with_hook(
    port: &SettingsPortImpl,
    bytes: &SettingsBytes,
    cancel: &SettingsCancelFlag,
    root_epoch: SettingsRootEpoch,
    mut hook: impl FnMut(SettingsPoint),
) -> SettingsWriteOutcome {
    if cancel.is_cancelled() {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled);
    }
    if let Err(reason) = port.check_before_publish(cancel, root_epoch) {
        return SettingsWriteOutcome::Refused(reason);
    }
    match inspect_target(&port.root_fd) {
        InspectedTarget::Absent => {}
        InspectedTarget::Present { .. } | InspectedTarget::Changed => {
            return SettingsWriteOutcome::Refused(SettingsFileRefusal::Changed);
        }
        InspectedTarget::Unsafe => {
            return SettingsWriteOutcome::Refused(SettingsFileRefusal::UnsafeTarget);
        }
        InspectedTarget::TooLarge => {
            return SettingsWriteOutcome::Refused(SettingsFileRefusal::TooLarge);
        }
        InspectedTarget::IoFailed => {
            return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable);
        }
    }
    let fd = match openat(
        &port.root_fd,
        ".",
        OFlags::RDWR | OFlags::TMPFILE | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    ) {
        Ok(fd) => fd,
        Err(Errno::OPNOTSUPP | Errno::INVAL) => {
            return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unsupported);
        }
        Err(_) => return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable),
    };
    if fchmod(&fd, Mode::RUSR | Mode::WUSR).is_err() {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable);
    }
    let mut file = File::from(fd);
    if !write_and_verify(&mut file, bytes.as_bytes(), port.temp_sync_should_fail()) {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable);
    }
    hook(SettingsPoint::CreateAfterTempWrite);
    hook(SettingsPoint::CreateBeforeLink);
    if cancel.is_cancelled() {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled);
    }
    if let Err(reason) = port.check_before_publish(cancel, root_epoch) {
        return SettingsWriteOutcome::Refused(reason);
    }
    match statat(&port.root_fd, SETTINGS_LEAF, AtFlags::SYMLINK_NOFOLLOW) {
        Err(Errno::NOENT) => {}
        Ok(_) => return SettingsWriteOutcome::Refused(SettingsFileRefusal::Changed),
        Err(_) => return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable),
    }
    match linkat(&file, "", &port.root_fd, SETTINGS_LEAF, AtFlags::EMPTY_PATH) {
        Ok(()) => {}
        Err(Errno::EXIST) => return SettingsWriteOutcome::Refused(SettingsFileRefusal::Changed),
        Err(Errno::OPNOTSUPP | Errno::INVAL) => {
            return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unsupported);
        }
        Err(_) => return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable),
    }
    hook(SettingsPoint::CreateAfterLink);
    // From here the target exists: no path deletion, retry or no-change claim.
    if cancel.is_cancelled() {
        return SettingsWriteOutcome::Unknown;
    }
    if port.root_fsync_should_fail() || fsync(&port.root_fd).is_err() {
        return SettingsWriteOutcome::Unknown;
    }
    if port.check_before_publish(cancel, root_epoch).is_err() {
        return SettingsWriteOutcome::Unknown;
    }
    let stat = match fstat(&file) {
        Ok(stat) => stat,
        Err(_) => return SettingsWriteOutcome::Unknown,
    };
    if !safe_metadata(&stat) || stat.st_size != bytes.len() as i64 {
        return SettingsWriteOutcome::Unknown;
    }
    let baseline = baseline_from_stat(&stat, sha256_bytes(bytes.as_bytes()));
    if cancel.is_cancelled() || port.check_before_publish(cancel, root_epoch).is_err() {
        return SettingsWriteOutcome::Unknown;
    }
    SettingsWriteOutcome::Created { baseline }
}

pub(super) fn replace_with_hook(
    port: &SettingsPortImpl,
    expected: &SettingsFileBaseline,
    bytes: &SettingsBytes,
    cancel: &SettingsCancelFlag,
    root_epoch: SettingsRootEpoch,
    mut hook: impl FnMut(SettingsPoint),
) -> SettingsWriteOutcome {
    if cancel.is_cancelled() {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled);
    }
    if let Err(reason) = port.check_before_publish(cancel, root_epoch) {
        return SettingsWriteOutcome::Refused(reason);
    }
    if let Err(reason) = verify_existing(port, expected) {
        return SettingsWriteOutcome::Refused(reason);
    }
    let (name, file, dev, ino) = match open_temp(port) {
        Ok(value) => value,
        Err(reason) => return SettingsWriteOutcome::Refused(reason),
    };
    let mut guard = TempGuard {
        root_fd: &port.root_fd,
        name,
        file,
        dev,
        ino,
        armed: true,
    };
    if !write_and_verify(
        &mut guard.file,
        bytes.as_bytes(),
        port.temp_sync_should_fail(),
    ) {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable);
    }
    hook(SettingsPoint::ReplaceAfterTempWrite);
    if cancel.is_cancelled() {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled);
    }
    if let Err(reason) = port.check_before_publish(cancel, root_epoch) {
        return SettingsWriteOutcome::Refused(reason);
    }
    hook(SettingsPoint::ReplaceBeforeBaselineRecheck);
    if let Err(reason) = verify_existing(port, expected) {
        return SettingsWriteOutcome::Refused(reason);
    }
    if cancel.is_cancelled() {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled);
    }
    hook(SettingsPoint::ReplaceBeforeRename);
    if let Err(reason) = port.check_before_publish(cancel, root_epoch) {
        return SettingsWriteOutcome::Refused(reason);
    }
    if cancel.is_cancelled() {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled);
    }
    match renameat(
        &port.root_fd,
        guard.name.as_str(),
        &port.root_fd,
        SETTINGS_LEAF,
    ) {
        Ok(()) => {
            guard.armed = false;
        }
        Err(Errno::OPNOTSUPP | Errno::INVAL | Errno::XDEV) => {
            return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unsupported);
        }
        Err(_) => return SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable),
    }
    hook(SettingsPoint::ReplaceAfterRename);
    // The replacement is visible now; any later doubt is Unknown, never a
    // second rename/delete or an unconfirmed success.
    if cancel.is_cancelled() {
        return SettingsWriteOutcome::Unknown;
    }
    if port.root_fsync_should_fail() || fsync(&port.root_fd).is_err() {
        return SettingsWriteOutcome::Unknown;
    }
    hook(SettingsPoint::ReplaceAfterDirSync);
    if port.check_before_publish(cancel, root_epoch).is_err() {
        return SettingsWriteOutcome::Unknown;
    }
    hook(SettingsPoint::ReplaceBeforeReadback);
    match inspect_target(&port.root_fd) {
        InspectedTarget::Present {
            bytes: readback,
            baseline,
        } if readback.as_bytes() == bytes.as_bytes() => {
            if cancel.is_cancelled() || port.check_before_publish(cancel, root_epoch).is_err() {
                return SettingsWriteOutcome::Unknown;
            }
            SettingsWriteOutcome::Replaced { baseline }
        }
        _ => SettingsWriteOutcome::Unknown,
    }
}

fn verify_existing(
    port: &SettingsPortImpl,
    expected: &SettingsFileBaseline,
) -> Result<(), SettingsFileRefusal> {
    match inspect_target(&port.root_fd) {
        InspectedTarget::Present { baseline, .. } if &baseline == expected => Ok(()),
        InspectedTarget::Present { .. } | InspectedTarget::Absent | InspectedTarget::Changed => {
            Err(SettingsFileRefusal::Changed)
        }
        InspectedTarget::Unsafe => Err(SettingsFileRefusal::UnsafeTarget),
        InspectedTarget::TooLarge => Err(SettingsFileRefusal::TooLarge),
        InspectedTarget::IoFailed => Err(SettingsFileRefusal::Unavailable),
    }
}

fn open_temp(port: &SettingsPortImpl) -> Result<(String, File, u64, u64), SettingsFileRefusal> {
    for _ in 0..32 {
        let name = next_settings_temp_name();
        match openat(
            &port.root_fd,
            name.as_str(),
            OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        ) {
            Ok(fd) => {
                let file = File::from(fd);
                let Ok(initial) = fstat(&file) else {
                    return Err(SettingsFileRefusal::Unavailable);
                };
                if fchmod(&file, Mode::RUSR | Mode::WUSR).is_err() {
                    cleanup_temp(&port.root_fd, &name, &file, initial.st_dev, initial.st_ino);
                    return Err(SettingsFileRefusal::Unavailable);
                }
                let Ok(stat) = fstat(&file) else {
                    cleanup_temp(&port.root_fd, &name, &file, initial.st_dev, initial.st_ino);
                    return Err(SettingsFileRefusal::Unavailable);
                };
                if !candidate_metadata_ok(&stat) {
                    cleanup_temp(&port.root_fd, &name, &file, stat.st_dev, stat.st_ino);
                    return Err(SettingsFileRefusal::Unavailable);
                }
                return Ok((name, file, stat.st_dev, stat.st_ino));
            }
            Err(Errno::EXIST) => continue,
            Err(Errno::OPNOTSUPP | Errno::INVAL) => {
                return Err(SettingsFileRefusal::Unsupported);
            }
            Err(_) => return Err(SettingsFileRefusal::Unavailable),
        }
    }
    Err(SettingsFileRefusal::Unavailable)
}

fn candidate_metadata_ok(stat: &rustix::fs::Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
        && stat.st_uid == geteuid().as_raw()
        && (stat.st_mode & 0o7777) == 0o600
}

fn write_and_verify(file: &mut File, bytes: &[u8], fail_sync: bool) -> bool {
    if bytes.len() > MAX_SETTINGS_BYTES {
        return false;
    }
    if file.write_all(bytes).is_err() || file.flush().is_err() || file.sync_all().is_err() {
        return false;
    }
    if fail_sync {
        return false;
    }
    let Ok(stat) = fstat(&*file) else {
        return false;
    };
    if !candidate_metadata_ok(&stat) || stat.st_size != bytes.len() as i64 {
        return false;
    }
    if file.seek(SeekFrom::Start(0)).is_err() {
        return false;
    }
    let mut seen = vec![0u8; bytes.len()];
    if file.read_exact(&mut seen).is_err() || seen != bytes {
        return false;
    }
    let mut extra = [0u8; 1];
    matches!(file.read(&mut extra), Ok(0))
}

struct TempGuard<'a> {
    root_fd: &'a OwnedFd,
    name: String,
    file: File,
    dev: u64,
    ino: u64,
    armed: bool,
}

impl Drop for TempGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            cleanup_temp(self.root_fd, &self.name, &self.file, self.dev, self.ino);
        }
    }
}

pub(super) fn cleanup_temp(root_fd: &OwnedFd, name: &str, file: &File, dev: u64, ino: u64) {
    let Ok(fd_stat) = fstat(file) else {
        return;
    };
    if fd_stat.st_dev != dev || fd_stat.st_ino != ino {
        return;
    }
    let Ok(path_stat) = statat(root_fd, name, AtFlags::SYMLINK_NOFOLLOW) else {
        return;
    };
    if path_stat.st_dev != dev
        || path_stat.st_ino != ino
        || FileType::from_raw_mode(path_stat.st_mode) != FileType::RegularFile
    {
        return;
    }
    let _ = unlinkat(root_fd, name, AtFlags::empty());
}
