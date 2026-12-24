//! Observation helpers shared by the per-entry recovery table.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;

use nekooffice_storage::trash::{CreatedDir, PathBytes, TrashRecord, TrashView};
use rustix::fs::{AtFlags, fstat, unlinkat};

use super::TrashRefusal;
use super::fault;
use super::root::{
    append_record, hash_fd, identity_matches, open_dir, open_journal, open_private_file,
    open_source, payload_path, walk_dir, xattrs_match,
};
use crate::linux_verified_root::trash_file::TrashRoot;

fn parts_of(parts: &[PathBytes]) -> Option<Vec<Vec<u8>>> {
    parts.iter().map(PathBytes::to_bytes).collect()
}

pub(super) fn reload(entry: &rustix::fd::OwnedFd) -> Result<(TrashView, u64), TrashRefusal> {
    let (_, view, seq) = open_journal(entry)?;
    Ok((view, seq))
}

pub(super) fn append(
    entry: &rustix::fd::OwnedFd,
    record: &TrashRecord,
) -> Result<(), TrashRefusal> {
    let (view, seq) = reload(entry)?;
    append_record(entry, &view, seq, record)
}

pub(super) fn attention(entry: &rustix::fd::OwnedFd, reason: &str) -> Result<(), TrashRefusal> {
    let record = TrashRecord::NeedsAttention {
        reason: reason.to_owned(),
    };
    fault::scope("recover.attention", || append(entry, &record))
}

pub(super) fn source_matches(parent: &rustix::fd::OwnedFd, leaf: &[u8], view: &TrashView) -> bool {
    match open_source(parent, leaf) {
        Ok((fd, stat)) => {
            identity_matches(&stat, &view.meta.source)
                && hash_fd(&fd).ok().as_ref() == Some(&view.meta.payload_sha256)
                && xattrs_match(&fd, &view.meta.xattrs, false)
        }
        Err(_) => false,
    }
}

pub(super) fn original_parent(
    root: &TrashRoot,
    view: &TrashView,
    create: bool,
) -> Option<(rustix::fd::OwnedFd, Vec<u8>)> {
    let parts = parts_of(&view.meta.original_parent)?;
    let leaf = view.meta.original_leaf.to_bytes()?;
    let parent = walk_dir(root.root_fd(), &parts, create, &mut Vec::new()).ok()?;
    Some((parent, leaf))
}

pub(super) fn cleanup_created(root: &TrashRoot, created: &[Vec<PathBytes>]) {
    for path in created.iter().rev() {
        let Some(parts) = parts_of(path) else {
            continue;
        };
        let Some((leaf, parent_parts)) = parts.split_last() else {
            continue;
        };
        let Ok(parent) = walk_dir(root.root_fd(), parent_parts, false, &mut Vec::new()) else {
            continue;
        };
        let Ok(Some(fd)) = open_dir(&parent, OsStr::from_bytes(leaf)) else {
            continue;
        };
        let Ok(mut reader) = rustix::fs::Dir::read_from(&fd) else {
            continue;
        };
        let mut empty = true;
        loop {
            match reader.read() {
                None => break,
                Some(Ok(entry)) => {
                    let name = entry.file_name().to_bytes();
                    if name != b"." && name != b".." {
                        empty = false;
                        break;
                    }
                }
                Some(Err(_)) => {
                    empty = false;
                    break;
                }
            }
        }
        if empty {
            let _ = unlinkat(&parent, OsStr::from_bytes(leaf), AtFlags::REMOVEDIR);
        }
    }
}

pub(super) fn cleanup_verified_dirs(root: &TrashRoot, dirs: &[CreatedDir]) {
    for dir in dirs.iter().rev() {
        let Some(parts): Option<Vec<Vec<u8>>> =
            dir.components.iter().map(PathBytes::to_bytes).collect()
        else {
            continue;
        };
        let Some((leaf, parent_parts)) = parts.split_last() else {
            continue;
        };
        let Ok(parent) = walk_dir(root.root_fd(), parent_parts, false, &mut Vec::new()) else {
            continue;
        };
        let Ok(Some(fd)) = open_dir(&parent, OsStr::from_bytes(leaf)) else {
            continue;
        };
        let Ok(stat) = fstat(&fd) else {
            continue;
        };
        if stat.st_dev != dir.dev || stat.st_ino != dir.ino {
            continue;
        }
        let Ok(mut reader) = rustix::fs::Dir::read_from(&fd) else {
            continue;
        };
        let mut empty = true;
        loop {
            match reader.read() {
                None => break,
                Some(Ok(entry)) => {
                    let name = entry.file_name().to_bytes();
                    if name != b"." && name != b".." {
                        empty = false;
                        break;
                    }
                }
                Some(Err(_)) => {
                    empty = false;
                    break;
                }
            }
        }
        if empty {
            let _ = unlinkat(&parent, OsStr::from_bytes(leaf), AtFlags::REMOVEDIR);
        }
    }
}

pub(super) fn prefix_matches_temp(
    entry: &rustix::fd::OwnedFd,
    parent: &rustix::fd::OwnedFd,
    name: &[u8],
    view: &TrashView,
) -> bool {
    let Ok((temp, stat)) = open_private_file(parent, name) else {
        return false;
    };
    if stat.st_size < 0 || stat.st_size as u64 > view.meta.payload_len {
        return false;
    }
    let Ok(payload) = payload_path(entry) else {
        return false;
    };
    let mut a = File::from(payload);
    let mut b = File::from(temp);
    let mut left = stat.st_size as u64;
    let mut ba = [0u8; 16 * 1024];
    let mut bb = [0u8; 16 * 1024];
    while left > 0 {
        let want = left.min(ba.len() as u64) as usize;
        if a.read_exact(&mut ba[..want]).is_err() || b.read_exact(&mut bb[..want]).is_err() {
            return false;
        }
        if ba[..want] != bb[..want] {
            return false;
        }
        left -= want as u64;
    }
    true
}

pub(super) fn recover_restore_intent_data(
    entry: &rustix::fd::OwnedFd,
) -> Result<(Vec<u8>, Vec<Vec<PathBytes>>), TrashRefusal> {
    let (_, view, _) = open_journal(entry)?;
    let data = view.restore_intent.ok_or(TrashRefusal::Corrupt)?;
    let temp = data.temp_name.to_bytes().ok_or(TrashRefusal::Corrupt)?;
    Ok((temp, data.created_dirs))
}
