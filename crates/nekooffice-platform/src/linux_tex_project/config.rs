//! Config leaf read with bounded bytes and full stat-signature checks.

use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::tex_project::{
    TEX_PROJECT_CONFIG_LEAF, TEX_PROJECT_MAX_CONFIG_BYTES, TexProjectConfigBytes,
    TexProjectConfigRead, TexProjectFileSignature, TexProjectSnapshotRefusal,
};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, Stat, fstat, openat, statat};
use rustix::io::Errno;

use super::fault::{Fault, action, errno as fault_errno};
use super::mapping::{config_open, config_statat};
use crate::linux_file_observation::stat_signature;

macro_rules! boundary {
    ($point:ident, $cancel:ident, $returned:expr) => {{
        action(Fault::$point);
        if $cancel.is_cancelled() {
            return $returned;
        }
    }};
}

pub(super) fn signature_string(stat: &Stat) -> String {
    format!("{}:nlink={}", stat_signature(stat), stat.st_nlink)
}

pub(super) fn file_signature(stat: &Stat) -> Result<TexProjectFileSignature, ()> {
    TexProjectFileSignature::new(signature_string(stat)).map_err(|_| ())
}

fn is_regular_file(stat: &Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
}

fn same_file_identity(a: &Stat, b: &Stat) -> bool {
    a.st_dev == b.st_dev && a.st_ino == b.st_ino
}

enum BoundedRead {
    Complete(Vec<u8>),
    Changed,
    Cancelled,
    Unavailable,
}

fn read_config_bounded(file: &mut File, initial_len: usize, cancel: &CancelFlag) -> BoundedRead {
    let mut bytes = Vec::with_capacity(initial_len.min(TEX_PROJECT_MAX_CONFIG_BYTES));
    let mut buffer = [0u8; 8192];
    let mut total = 0usize;
    loop {
        if cancel.is_cancelled() {
            return BoundedRead::Cancelled;
        }
        let remaining = TEX_PROJECT_MAX_CONFIG_BYTES
            .saturating_add(1)
            .saturating_sub(total);
        if remaining == 0 {
            return BoundedRead::Changed;
        }
        let limit = remaining.min(buffer.len());
        match file.read(&mut buffer[..limit]) {
            Ok(0) => break,
            Ok(read) => {
                total = match total.checked_add(read) {
                    Some(next) if next <= TEX_PROJECT_MAX_CONFIG_BYTES => next,
                    _ => return BoundedRead::Changed,
                };
                bytes.extend_from_slice(&buffer[..read]);
            }
            Err(_) => return BoundedRead::Unavailable,
        }
    }
    if cancel.is_cancelled() {
        return BoundedRead::Cancelled;
    }
    BoundedRead::Complete(bytes)
}

pub(super) fn read_config(
    root_fd: &OwnedFd,
    cancel: &CancelFlag,
) -> Result<TexProjectConfigRead, TexProjectSnapshotRefusal> {
    if cancel.is_cancelled() {
        return Err(TexProjectSnapshotRefusal::Cancelled);
    }
    let stat = match fault_errno(Fault::ConfigStatat, || {
        statat(root_fd, TEX_PROJECT_CONFIG_LEAF, AtFlags::SYMLINK_NOFOLLOW)
    }) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return Ok(TexProjectConfigRead::Absent),
        Err(error) => return Err(config_statat(error)),
    };
    if !is_regular_file(&stat) {
        return Err(TexProjectSnapshotRefusal::Unsafe);
    }
    if stat.st_size < 0 {
        return Err(TexProjectSnapshotRefusal::Unavailable);
    }
    if stat.st_size as u64 > TEX_PROJECT_MAX_CONFIG_BYTES as u64 {
        return Err(TexProjectSnapshotRefusal::ConfigTooLarge);
    }
    let fd = match fault_errno(Fault::ConfigOpen, || {
        openat(
            root_fd,
            TEX_PROJECT_CONFIG_LEAF,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )
    }) {
        Ok(fd) => fd,
        Err(error) => return Err(config_open(error)),
    };
    boundary!(
        ConfigAfterOpen,
        cancel,
        Err(TexProjectSnapshotRefusal::Cancelled)
    );
    let mut file = File::from(fd);
    let start = match fault_errno(Fault::ConfigFstatStart, || fstat(&file)) {
        Ok(stat) => stat,
        Err(_) => return Err(TexProjectSnapshotRefusal::Unavailable),
    };
    boundary!(
        ConfigFstatStart,
        cancel,
        Err(TexProjectSnapshotRefusal::Cancelled)
    );
    if !is_regular_file(&start) {
        return Err(TexProjectSnapshotRefusal::Unsafe);
    }
    if !same_file_identity(&start, &stat) {
        return Err(TexProjectSnapshotRefusal::Changed);
    }
    let start_sig = stat_signature(&start);
    let start_nlink = start.st_nlink;
    let initial_len = usize::try_from(start.st_size).unwrap_or(TEX_PROJECT_MAX_CONFIG_BYTES);
    action(Fault::ConfigBeforeRead);
    let bytes = match read_config_bounded(&mut file, initial_len, cancel) {
        BoundedRead::Complete(bytes) => bytes,
        BoundedRead::Changed => return Err(TexProjectSnapshotRefusal::Changed),
        BoundedRead::Cancelled => return Err(TexProjectSnapshotRefusal::Cancelled),
        BoundedRead::Unavailable => return Err(TexProjectSnapshotRefusal::Unavailable),
    };
    boundary!(
        ConfigAfterRead,
        cancel,
        Err(TexProjectSnapshotRefusal::Cancelled)
    );
    let end = match fault_errno(Fault::ConfigFstatEnd, || fstat(&file)) {
        Ok(stat) => stat,
        Err(_) => return Err(TexProjectSnapshotRefusal::Unavailable),
    };
    boundary!(
        ConfigFstatEnd,
        cancel,
        Err(TexProjectSnapshotRefusal::Cancelled)
    );
    if !is_regular_file(&end) {
        return Err(TexProjectSnapshotRefusal::Unsafe);
    }
    if !same_file_identity(&end, &start)
        || end.st_nlink != start_nlink
        || stat_signature(&end) != start_sig
    {
        return Err(TexProjectSnapshotRefusal::Changed);
    }
    action(Fault::ConfigBeforePostStatat);
    let post = match fault_errno(Fault::ConfigPostStatat, || {
        statat(root_fd, TEX_PROJECT_CONFIG_LEAF, AtFlags::SYMLINK_NOFOLLOW)
    }) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return Err(TexProjectSnapshotRefusal::Changed),
        Err(error) => return Err(config_statat(error)),
    };
    boundary!(
        ConfigPostStatat,
        cancel,
        Err(TexProjectSnapshotRefusal::Cancelled)
    );
    if !is_regular_file(&post) {
        return Err(TexProjectSnapshotRefusal::Unsafe);
    }
    if !same_file_identity(&post, &start)
        || post.st_nlink != start_nlink
        || stat_signature(&post) != start_sig
    {
        return Err(TexProjectSnapshotRefusal::Changed);
    }
    let bytes =
        TexProjectConfigBytes::new(bytes).map_err(|_| TexProjectSnapshotRefusal::ConfigTooLarge)?;
    Ok(TexProjectConfigRead::Present(bytes))
}
