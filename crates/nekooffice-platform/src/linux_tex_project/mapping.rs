//! Frozen errno classification for the Linux TeX project snapshot adapter.

use nekooffice_storage::tex_project::{
    TexProjectMainRefusal, TexProjectRootIdentity, TexProjectSnapshotRefusal,
};
use rustix::fs::{FileType, Stat};
use rustix::io::Errno;

pub(super) fn snapshot_root_open(error: Errno) -> TexProjectSnapshotRefusal {
    match error {
        Errno::NOENT => TexProjectSnapshotRefusal::RootMissing,
        Errno::NOTDIR => TexProjectSnapshotRefusal::RootNotDirectory,
        Errno::LOOP => TexProjectSnapshotRefusal::UnsafePath,
        Errno::ACCESS | Errno::PERM => TexProjectSnapshotRefusal::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => TexProjectSnapshotRefusal::Unsupported,
        _ => TexProjectSnapshotRefusal::Unavailable,
    }
}

pub(super) fn main_root_open(error: Errno) -> TexProjectMainRefusal {
    match error {
        Errno::NOENT | Errno::NOTDIR | Errno::LOOP => TexProjectMainRefusal::RootChanged,
        Errno::ACCESS | Errno::PERM => TexProjectMainRefusal::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => TexProjectMainRefusal::Unsupported,
        _ => TexProjectMainRefusal::Unavailable,
    }
}

pub(super) fn config_statat(error: Errno) -> TexProjectSnapshotRefusal {
    match error {
        Errno::ACCESS | Errno::PERM => TexProjectSnapshotRefusal::PermissionDenied,
        Errno::LOOP => TexProjectSnapshotRefusal::Unsafe,
        _ => TexProjectSnapshotRefusal::Unavailable,
    }
}

pub(super) fn config_open(error: Errno) -> TexProjectSnapshotRefusal {
    match error {
        Errno::NOENT => TexProjectSnapshotRefusal::Changed,
        Errno::LOOP | Errno::ISDIR => TexProjectSnapshotRefusal::Unsafe,
        Errno::ACCESS | Errno::PERM => TexProjectSnapshotRefusal::PermissionDenied,
        _ => TexProjectSnapshotRefusal::Unavailable,
    }
}

pub(super) fn tree_stat(error: Errno) -> TexProjectSnapshotRefusal {
    match error {
        Errno::NOENT => TexProjectSnapshotRefusal::Changed,
        Errno::ACCESS | Errno::PERM => TexProjectSnapshotRefusal::PermissionDenied,
        _ => TexProjectSnapshotRefusal::Unavailable,
    }
}

pub(super) fn tree_dir_open(error: Errno) -> TexProjectSnapshotRefusal {
    match error {
        Errno::LOOP => TexProjectSnapshotRefusal::Unsafe,
        Errno::NOTDIR | Errno::NOENT => TexProjectSnapshotRefusal::Changed,
        Errno::ACCESS | Errno::PERM => TexProjectSnapshotRefusal::PermissionDenied,
        _ => TexProjectSnapshotRefusal::Unavailable,
    }
}

pub(super) fn main_open(error: Errno) -> TexProjectMainRefusal {
    match error {
        Errno::LOOP | Errno::XDEV => TexProjectMainRefusal::MainUnsafe,
        Errno::NOENT | Errno::NOTDIR => TexProjectMainRefusal::MainMissing,
        Errno::ISDIR => TexProjectMainRefusal::MainNotRegular,
        Errno::ACCESS | Errno::PERM => TexProjectMainRefusal::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => TexProjectMainRefusal::Unsupported,
        _ => TexProjectMainRefusal::Unavailable,
    }
}

pub(super) fn main_reresolve(error: Errno) -> TexProjectMainRefusal {
    match error {
        Errno::LOOP | Errno::XDEV => TexProjectMainRefusal::MainUnsafe,
        Errno::NOENT | Errno::NOTDIR => TexProjectMainRefusal::Changed,
        Errno::ACCESS | Errno::PERM => TexProjectMainRefusal::PermissionDenied,
        Errno::NOSYS | Errno::INVAL | Errno::OPNOTSUPP => TexProjectMainRefusal::Unsupported,
        _ => TexProjectMainRefusal::Unavailable,
    }
}

pub(super) fn is_regular(stat: &Stat) -> bool {
    FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
}

pub(super) fn identity_of(stat: &Stat) -> TexProjectRootIdentity {
    TexProjectRootIdentity::new(stat.st_dev, stat.st_ino, stat.st_uid, stat.st_mode)
}
