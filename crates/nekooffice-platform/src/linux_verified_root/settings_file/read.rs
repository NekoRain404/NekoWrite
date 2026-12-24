//! Bounded, no-follow read of the fixed settings leaf and stable baseline
//! observation used by both read and replacement prechecks.

use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;

use nekooffice_storage::settings::{
    SettingsBytes, SettingsCancelFlag, SettingsFileBaseline, SettingsFileRefusal,
    SettingsReadOutcome,
};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat, fstat, openat, statat};
use rustix::io::Errno;
use rustix::process::geteuid;

use super::{
    MAX_SETTINGS_BYTES, SETTINGS_LEAF, SettingsPortImpl, baseline_from_stat, settings_bytes,
    sha256_bytes,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadPoint {
    PathStat,
    Opened,
    Read,
}

pub(super) enum InspectedTarget {
    Absent,
    Present {
        bytes: SettingsBytes,
        baseline: SettingsFileBaseline,
    },
    Unsafe,
    TooLarge,
    Changed,
    IoFailed,
}

pub(super) fn read_existing(
    port: &SettingsPortImpl,
    cancel: &SettingsCancelFlag,
) -> SettingsReadOutcome {
    match inspect_target(&port.root_fd) {
        InspectedTarget::Absent => SettingsReadOutcome::Absent,
        InspectedTarget::Present { bytes, baseline } => {
            if cancel.is_cancelled() {
                SettingsReadOutcome::Refused(SettingsFileRefusal::Cancelled)
            } else {
                SettingsReadOutcome::Present { bytes, baseline }
            }
        }
        InspectedTarget::Unsafe => SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeTarget),
        InspectedTarget::TooLarge => SettingsReadOutcome::Refused(SettingsFileRefusal::TooLarge),
        InspectedTarget::Changed => SettingsReadOutcome::Refused(SettingsFileRefusal::Changed),
        InspectedTarget::IoFailed => SettingsReadOutcome::Indeterminate,
    }
}

pub(super) fn inspect_target(root_fd: &OwnedFd) -> InspectedTarget {
    inspect_target_impl(root_fd, |_| {})
}

#[cfg(test)]
pub(super) fn inspect_target_with_hook(
    root_fd: &OwnedFd,
    hook: impl FnMut(ReadPoint),
) -> InspectedTarget {
    inspect_target_impl(root_fd, hook)
}

fn inspect_target_impl(root_fd: &OwnedFd, mut hook: impl FnMut(ReadPoint)) -> InspectedTarget {
    let path_stat = match statat(root_fd, SETTINGS_LEAF, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return InspectedTarget::Absent,
        Err(_) => return InspectedTarget::IoFailed,
    };
    if !safe_metadata(&path_stat) {
        return InspectedTarget::Unsafe;
    }
    if path_stat.st_size < 0 {
        return InspectedTarget::Unsafe;
    }
    if path_stat.st_size as usize > MAX_SETTINGS_BYTES {
        return InspectedTarget::TooLarge;
    }
    hook(ReadPoint::PathStat);
    let fd = match openat(
        root_fd,
        SETTINGS_LEAF,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return InspectedTarget::Absent,
        Err(Errno::LOOP | Errno::ISDIR | Errno::NOTDIR) => return InspectedTarget::Unsafe,
        Err(_) => return InspectedTarget::IoFailed,
    };
    let opened = match fstat(&fd) {
        Ok(stat) => stat,
        Err(_) => return InspectedTarget::IoFailed,
    };
    if !safe_metadata(&opened) {
        return InspectedTarget::Unsafe;
    }
    if opened.st_dev != path_stat.st_dev || opened.st_ino != path_stat.st_ino {
        return InspectedTarget::Changed;
    }
    if opened.st_size < 0 {
        return InspectedTarget::Unsafe;
    }
    if opened.st_size as usize > MAX_SETTINGS_BYTES {
        return InspectedTarget::TooLarge;
    }
    hook(ReadPoint::Opened);
    let mut file = File::from(fd);
    let capacity = (opened.st_size as usize).min(MAX_SETTINGS_BYTES);
    let mut bytes = Vec::with_capacity(capacity);
    let mut buffer = [0u8; 8192];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if bytes.len().saturating_add(read) > MAX_SETTINGS_BYTES {
                    return InspectedTarget::TooLarge;
                }
                bytes.extend_from_slice(&buffer[..read]);
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return InspectedTarget::IoFailed,
        }
    }
    hook(ReadPoint::Read);
    let after = match fstat(&file) {
        Ok(stat) => stat,
        Err(_) => return InspectedTarget::IoFailed,
    };
    if !safe_metadata(&after)
        || after.st_dev != opened.st_dev
        || after.st_ino != opened.st_ino
        || after.st_size != bytes.len() as i64
        || crate::linux_file_observation::stat_signature(&after)
            != crate::linux_file_observation::stat_signature(&opened)
    {
        return InspectedTarget::Changed;
    }
    let path_after = match statat(root_fd, SETTINGS_LEAF, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return InspectedTarget::Changed,
        Err(_) => return InspectedTarget::IoFailed,
    };
    if !safe_metadata(&path_after)
        || path_after.st_dev != after.st_dev
        || path_after.st_ino != after.st_ino
        || crate::linux_file_observation::stat_signature(&path_after)
            != crate::linux_file_observation::stat_signature(&after)
    {
        return InspectedTarget::Changed;
    }
    let Ok(bytes) = settings_bytes(bytes) else {
        return InspectedTarget::TooLarge;
    };
    let baseline = baseline_from_stat(&after, sha256_bytes(bytes.as_bytes()));
    InspectedTarget::Present { bytes, baseline }
}

pub(super) fn safe_metadata(stat: &Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
        && stat.st_uid == geteuid().as_raw()
        && (stat.st_mode & 0o7777) == 0o600
        && stat.st_nlink == 1
}
