//! Exact stat identity comparison for discovery and resource probes.
//!
//! The shared `stat_signature` covers dev/ino/mode/size/mtime/ctime; adding
//! `nlink` catches hard-link aliasing changes that do not alter mtime/ctime.

use rustix::fs::{FileType, Stat};

pub(super) fn signature(stat: &Stat) -> String {
    format!(
        "{}:nlink={}",
        crate::linux_file_observation::stat_signature(stat),
        stat.st_nlink
    )
}

pub(super) fn is_regular(stat: &Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
}

/// Negative `st_size` or a size that cannot be represented as `u64` is
/// reported by callers as unreadable/rejected instead of wrapping.
pub(super) fn size(stat: &Stat) -> Option<u64> {
    u64::try_from(stat.st_size).ok()
}
