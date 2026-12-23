//! Bounded-prefix enumeration relative to the opened root directory fd.

use std::ffi::{OsStr, OsString};
use std::os::fd::OwnedFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use nekooffice_storage::root_inventory::{
    ROOT_INVENTORY_MAX_ENTRIES, ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES,
    ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES, RootInventoryEntry, RootInventoryEntryKind,
    RootInventoryFailure, RootInventoryListing, RootInventoryName, RootInventoryTruncation,
};
use rustix::fs::{AtFlags, Dir, FileType, Stat, statat};
use rustix::io::Errno;

use super::open::open_root;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EntryMetadata {
    pub(super) kind: RootInventoryEntryKind,
    pub(super) size_bytes: Option<u64>,
}

pub(super) fn list_root(base: &OsStr) -> Result<RootInventoryListing, RootInventoryFailure> {
    list_from_open(base, open_root)
}

/// Enumeration seam: `open` is the only way the root fd is acquired, so an
/// open failure returns immediately and cannot fall through to another open
/// mode or a plain `read_dir`.
pub(super) fn list_from_open(
    base: &OsStr,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, RootInventoryFailure>,
) -> Result<RootInventoryListing, RootInventoryFailure> {
    let dir_fd = open(base)?;
    let mut dir = Dir::read_from(&dir_fd).map_err(|_| RootInventoryFailure::Unavailable)?;
    let names = std::iter::from_fn(|| match dir.read() {
        None => None,
        Some(Err(error)) => Some(Err(error)),
        Some(Ok(entry)) => Some(Ok(OsString::from_vec(
            entry.file_name().to_bytes().to_vec(),
        ))),
    });
    collect_listing(names, |name| {
        let stat = statat(&dir_fd, name, AtFlags::SYMLINK_NOFOLLOW)
            .map_err(|_| RootInventoryFailure::Unavailable)?;
        metadata_from_stat(&stat)
    })
}

/// The frozen truncation priority (G6): entry limit, then single-name length,
/// then total name bytes. The triggering name is neither counted nor statted.
pub(super) fn collect_listing(
    names: impl Iterator<Item = Result<OsString, Errno>>,
    mut stat: impl FnMut(&OsStr) -> Result<EntryMetadata, RootInventoryFailure>,
) -> Result<RootInventoryListing, RootInventoryFailure> {
    let mut entries: Vec<RootInventoryEntry> = Vec::new();
    let mut total_name_bytes = 0usize;
    let mut truncated = None;

    for item in names {
        let raw = item.map_err(|_| RootInventoryFailure::Unavailable)?;
        let bytes = raw.as_bytes();
        if bytes == b"." || bytes == b".." {
            continue;
        }
        if entries.len() >= ROOT_INVENTORY_MAX_ENTRIES {
            truncated = Some(RootInventoryTruncation::EntryLimit);
            break;
        }
        if bytes.len() > ROOT_INVENTORY_MAX_ENTRY_NAME_BYTES {
            truncated = Some(RootInventoryTruncation::EntryNameTooLong);
            break;
        }
        let next_total = total_name_bytes
            .checked_add(bytes.len())
            .filter(|total| *total <= ROOT_INVENTORY_MAX_TOTAL_NAME_BYTES);
        let Some(next_total) = next_total else {
            truncated = Some(RootInventoryTruncation::TotalNameBytes);
            break;
        };
        let name = RootInventoryName::new(raw).map_err(|_| RootInventoryFailure::Unavailable)?;
        let metadata = stat(name.as_os_str())?;
        let entry = RootInventoryEntry::new(name, metadata.kind, metadata.size_bytes)
            .map_err(|_| RootInventoryFailure::Unavailable)?;
        entries.push(entry);
        total_name_bytes = next_total;
    }

    RootInventoryListing::new(entries, truncated).map_err(|_| RootInventoryFailure::Unavailable)
}

pub(super) fn metadata_from_stat(stat: &Stat) -> Result<EntryMetadata, RootInventoryFailure> {
    metadata_from_mode_and_size(stat.st_mode, stat.st_size)
}

/// Map every unsupported object type to `Unknown` and keep a size only for
/// regular files. A negative `st_size` cannot be a valid file size, so fail
/// closed instead of casting.
pub(super) fn metadata_from_mode_and_size(
    mode: u32,
    raw_size: i64,
) -> Result<EntryMetadata, RootInventoryFailure> {
    let kind = kind_from_file_type(FileType::from_raw_mode(mode));
    let size_bytes = match kind {
        RootInventoryEntryKind::RegularFile => {
            Some(u64::try_from(raw_size).map_err(|_| RootInventoryFailure::Unavailable)?)
        }
        _ => None,
    };
    Ok(EntryMetadata { kind, size_bytes })
}

fn kind_from_file_type(file_type: FileType) -> RootInventoryEntryKind {
    match file_type {
        FileType::Directory => RootInventoryEntryKind::Directory,
        FileType::RegularFile => RootInventoryEntryKind::RegularFile,
        FileType::Symlink => RootInventoryEntryKind::Symlink,
        FileType::Fifo => RootInventoryEntryKind::Fifo,
        FileType::Socket => RootInventoryEntryKind::Socket,
        FileType::BlockDevice => RootInventoryEntryKind::BlockDevice,
        FileType::CharacterDevice => RootInventoryEntryKind::CharacterDevice,
        FileType::Unknown => RootInventoryEntryKind::Unknown,
    }
}
