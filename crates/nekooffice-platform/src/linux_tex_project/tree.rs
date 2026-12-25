//! Config leaf read and bounded tree enumeration relative to one opened root
//! fd. Every call is read-only and never follows symlinks.

use std::ffi::OsString;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::tex_project::{
    TEX_PROJECT_EXCLUDED_NAMES, TEX_PROJECT_MAX_DEPTH, TEX_PROJECT_MAX_ENTRIES,
    TEX_PROJECT_MAX_ENTRY_NAME_BYTES, TEX_PROJECT_MAX_SCANNED_ENTRIES,
    TEX_PROJECT_MAX_TOTAL_NAME_BYTES, TexProjectEntryKind, TexProjectEntryName, TexProjectNode,
    TexProjectRootIdentity, TexProjectSnapshot, TexProjectSnapshotOutcome,
    TexProjectSnapshotRefusal, TexProjectSnapshotRequest, TexProjectTree, TexProjectTruncation,
};
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, Stat, fstat, openat, statat};

use super::config::{file_signature, read_config};
use super::fault::{Fault, action, errno as fault_errno};
use super::mapping::{snapshot_root_open, tree_dir_open, tree_stat};
use super::open::open_project_root;

pub(super) fn kind_from_mode(mode: u32) -> TexProjectEntryKind {
    match FileType::from_raw_mode(mode) {
        FileType::Directory => TexProjectEntryKind::Directory,
        FileType::RegularFile => TexProjectEntryKind::RegularFile,
        FileType::Symlink => TexProjectEntryKind::Symlink,
        FileType::Fifo => TexProjectEntryKind::Fifo,
        FileType::Socket => TexProjectEntryKind::Socket,
        FileType::BlockDevice => TexProjectEntryKind::BlockDevice,
        FileType::CharacterDevice => TexProjectEntryKind::CharacterDevice,
        FileType::Unknown => TexProjectEntryKind::Unknown,
    }
}

fn same_identity(a: &Stat, b: &Stat) -> bool {
    a.st_dev == b.st_dev && a.st_ino == b.st_ino
}

fn is_excluded(bytes: &[u8]) -> bool {
    TEX_PROJECT_EXCLUDED_NAMES
        .iter()
        .any(|name| name.as_bytes() == bytes)
}

pub(super) fn truncation_priority(reason: TexProjectTruncation) -> u8 {
    match reason {
        TexProjectTruncation::EntryLimit => 5,
        TexProjectTruncation::ScannedEntryLimit => 4,
        TexProjectTruncation::EntryNameTooLong => 3,
        TexProjectTruncation::TotalNameBytes => 2,
        TexProjectTruncation::DepthLimit => 1,
    }
}

pub(super) fn entry_boundary(
    name_len: usize,
    entries: usize,
    name_bytes: usize,
) -> Option<TexProjectTruncation> {
    if entries >= TEX_PROJECT_MAX_ENTRIES {
        return Some(TexProjectTruncation::EntryLimit);
    }
    if name_len > TEX_PROJECT_MAX_ENTRY_NAME_BYTES {
        return Some(TexProjectTruncation::EntryNameTooLong);
    }
    if name_bytes.saturating_add(name_len) > TEX_PROJECT_MAX_TOTAL_NAME_BYTES {
        return Some(TexProjectTruncation::TotalNameBytes);
    }
    None
}

struct WalkState {
    truncation: Option<TexProjectTruncation>,
    stop: bool,
    scanned: usize,
    entries: usize,
    name_bytes: usize,
}

impl WalkState {
    fn note(&mut self, reason: TexProjectTruncation) {
        let replace = self
            .truncation
            .is_none_or(|old| truncation_priority(reason) > truncation_priority(old));
        if replace {
            self.truncation = Some(reason);
        }
        if !matches!(
            reason,
            TexProjectTruncation::DepthLimit | TexProjectTruncation::ScannedEntryLimit
        ) {
            self.stop = true;
        }
    }
}

fn read_names(
    dir_fd: &OwnedFd,
    state: &mut WalkState,
    cancel: &CancelFlag,
) -> Result<(Vec<OsString>, bool), TexProjectSnapshotRefusal> {
    let mut dir = Dir::read_from(dir_fd).map_err(|_| TexProjectSnapshotRefusal::Unavailable)?;
    let mut names = Vec::new();
    let mut exceeded = false;
    loop {
        if cancel.is_cancelled() {
            return Err(TexProjectSnapshotRefusal::Cancelled);
        }
        match dir.read() {
            None => break,
            Some(Err(_)) => return Err(TexProjectSnapshotRefusal::Unavailable),
            Some(Ok(entry)) => {
                let bytes = entry.file_name().to_bytes();
                if bytes == b"." || bytes == b".." {
                    continue;
                }
                state.scanned = state.scanned.saturating_add(1);
                if state.scanned > TEX_PROJECT_MAX_SCANNED_ENTRIES {
                    state.note(TexProjectTruncation::ScannedEntryLimit);
                    exceeded = true;
                    break;
                }
                names.push(OsString::from_vec(bytes.to_vec()));
            }
        }
    }
    Ok((names, exceeded))
}

fn walk_dir(
    dir_fd: &OwnedFd,
    depth: u8,
    state: &mut WalkState,
    cancel: &CancelFlag,
) -> Result<Vec<TexProjectNode>, TexProjectSnapshotRefusal> {
    let (names, scan_exceeded) = read_names(dir_fd, state, cancel)?;
    let mut nodes = Vec::new();
    for name in names {
        action(Fault::TreeBeforeEntry);
        if cancel.is_cancelled() {
            return Err(TexProjectSnapshotRefusal::Cancelled);
        }
        if state.stop {
            break;
        }
        let bytes = name.as_bytes();
        if is_excluded(bytes) {
            continue;
        }
        let next_name_bytes = state.name_bytes.saturating_add(bytes.len());
        if let Some(reason) = entry_boundary(bytes.len(), state.entries, state.name_bytes) {
            state.note(reason);
            break;
        }
        let stat = match fault_errno(Fault::TreeStat, || {
            statat(dir_fd, &name, AtFlags::SYMLINK_NOFOLLOW)
        }) {
            Ok(stat) => stat,
            Err(error) => return Err(tree_stat(error)),
        };
        state.entries += 1;
        state.name_bytes = next_name_bytes;
        let kind = kind_from_mode(stat.st_mode);
        action(Fault::TreeAfterStat);
        let node = match kind {
            TexProjectEntryKind::RegularFile => {
                if stat.st_size < 0 {
                    return Err(TexProjectSnapshotRefusal::Unavailable);
                }
                let signature =
                    file_signature(&stat).map_err(|_| TexProjectSnapshotRefusal::Unavailable)?;
                let entry_name = TexProjectEntryName::new(name.clone())
                    .map_err(|_| TexProjectSnapshotRefusal::Unavailable)?;
                TexProjectNode::new(
                    entry_name,
                    kind,
                    Some(stat.st_size as u64),
                    Some(signature),
                    Vec::new(),
                )
                .map_err(|_| TexProjectSnapshotRefusal::Unavailable)?
            }
            TexProjectEntryKind::Directory => {
                let entry_name = TexProjectEntryName::new(name.clone())
                    .map_err(|_| TexProjectSnapshotRefusal::Unavailable)?;
                let children = if scan_exceeded {
                    Vec::new()
                } else if depth >= TEX_PROJECT_MAX_DEPTH as u8 {
                    state.note(TexProjectTruncation::DepthLimit);
                    Vec::new()
                } else {
                    let child_fd = match fault_errno(Fault::TreeDirOpen, || {
                        openat(
                            dir_fd,
                            &name,
                            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                            Mode::empty(),
                        )
                    }) {
                        Ok(fd) => fd,
                        Err(error) => return Err(tree_dir_open(error)),
                    };
                    let child_stat = match fault_errno(Fault::TreeDirFstat, || fstat(&child_fd)) {
                        Ok(stat) => stat,
                        Err(_) => return Err(TexProjectSnapshotRefusal::Unavailable),
                    };
                    if kind_from_mode(child_stat.st_mode) != TexProjectEntryKind::Directory
                        || !same_identity(&child_stat, &stat)
                    {
                        return Err(TexProjectSnapshotRefusal::Changed);
                    }
                    let mut children = walk_dir(&child_fd, depth + 1, state, cancel)?;
                    children.sort_by(|a, b| {
                        a.name()
                            .as_os_str()
                            .as_bytes()
                            .cmp(b.name().as_os_str().as_bytes())
                    });
                    children
                };
                TexProjectNode::new(entry_name, kind, None, None, children)
                    .map_err(|_| TexProjectSnapshotRefusal::Unavailable)?
            }
            _ => {
                let entry_name = TexProjectEntryName::new(name.clone())
                    .map_err(|_| TexProjectSnapshotRefusal::Unavailable)?;
                TexProjectNode::new(entry_name, kind, None, None, Vec::new())
                    .map_err(|_| TexProjectSnapshotRefusal::Unavailable)?
            }
        };
        nodes.push(node);
        if state.stop {
            break;
        }
    }
    if scan_exceeded {
        state.stop = true;
    }
    nodes.sort_by(|a, b| {
        a.name()
            .as_os_str()
            .as_bytes()
            .cmp(b.name().as_os_str().as_bytes())
    });
    Ok(nodes)
}

pub(super) fn read_tree(
    root_fd: &OwnedFd,
    cancel: &CancelFlag,
) -> Result<TexProjectTree, TexProjectSnapshotRefusal> {
    let mut state = WalkState {
        truncation: None,
        stop: false,
        scanned: 0,
        entries: 0,
        name_bytes: 0,
    };
    let entries = walk_dir(root_fd, 1, &mut state, cancel)?;
    if cancel.is_cancelled() {
        return Err(TexProjectSnapshotRefusal::Cancelled);
    }
    TexProjectTree::new(entries, state.truncation)
        .map_err(|_| TexProjectSnapshotRefusal::Unavailable)
}

pub(super) fn snapshot(
    request: &TexProjectSnapshotRequest,
    cancel: &CancelFlag,
) -> TexProjectSnapshotOutcome {
    if cancel.is_cancelled() {
        return TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Cancelled);
    }
    let root_fd = match fault_errno(Fault::RootOpen, || {
        open_project_root(request.root().as_os_str())
    }) {
        Ok(fd) => fd,
        Err(error) => {
            return TexProjectSnapshotOutcome::Refused(snapshot_root_open(error));
        }
    };
    action(Fault::RootAfterOpen);
    if cancel.is_cancelled() {
        return TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Cancelled);
    }
    let root_stat = match fault_errno(Fault::RootFstatStart, || fstat(&root_fd)) {
        Ok(stat) => stat,
        Err(_) => {
            return TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unavailable);
        }
    };
    action(Fault::RootFstatStart);
    if cancel.is_cancelled() {
        return TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Cancelled);
    }
    if FileType::from_raw_mode(root_stat.st_mode) != FileType::Directory {
        return TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::RootNotDirectory);
    }
    let root = TexProjectRootIdentity::new(
        root_stat.st_dev,
        root_stat.st_ino,
        root_stat.st_uid,
        root_stat.st_mode,
    );
    let config = match read_config(&root_fd, cancel) {
        Ok(config) => config,
        Err(refusal) => return TexProjectSnapshotOutcome::Refused(refusal),
    };
    let tree = match read_tree(&root_fd, cancel) {
        Ok(tree) => tree,
        Err(refusal) => return TexProjectSnapshotOutcome::Refused(refusal),
    };
    if cancel.is_cancelled() {
        return TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Cancelled);
    }
    let end = match fault_errno(Fault::RootFstatEnd, || fstat(&root_fd)) {
        Ok(stat) => stat,
        Err(_) => {
            return TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unavailable);
        }
    };
    action(Fault::RootFstatEnd);
    if cancel.is_cancelled() {
        return TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Cancelled);
    }
    let end_root = TexProjectRootIdentity::new(end.st_dev, end.st_ino, end.st_uid, end.st_mode);
    if end_root != root {
        return TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Changed);
    }
    TexProjectSnapshotOutcome::Snapshot(TexProjectSnapshot::new(root, tree, config))
}

#[cfg(test)]
pub(super) fn probe_scan(
    root: &std::ffi::OsStr,
) -> Result<(usize, usize, bool), TexProjectSnapshotRefusal> {
    let fd = open_project_root(root).map_err(snapshot_root_open)?;
    let mut state = WalkState {
        truncation: None,
        stop: false,
        scanned: 0,
        entries: 0,
        name_bytes: 0,
    };
    let (names, exceeded) = read_names(&fd, &mut state, &CancelFlag::new())?;
    Ok((names.len(), state.scanned, exceeded))
}
