//! In-place restore: intent, exclusive temp, durable publishing record,
//! no-replace rename, identity read-back, published, then payload removal.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::trash::{
    CreatedDir, Digest, PathBytes, TempIdentity, TrashMeta, TrashRecord, TrashState, TrashView,
};
use rustix::fs::{AtFlags, Mode, fchmod, fstat, unlinkat};

use super::fault;
use super::root::{
    append_record, apply_xattrs, ensure_dir, entry_dir, entry_dir_current, file_secure, hash_fd,
    open_dir, open_journal, open_source, payload_path, random_hex, rename_noreplace, root_secure,
    sync_fd, unlink_name, v1_dirs, walk_dir, write_new_file, xattrs_match,
};
use super::{TrashRefusal, TrashRestoreOutcome};
use crate::linux_verified_root::trash_file::TrashRoot;
use sha2::{Digest as ShaDigest, Sha256};

fn parts_of(parts: &[PathBytes]) -> Option<Vec<Vec<u8>>> {
    parts.iter().map(PathBytes::to_bytes).collect()
}

fn reload(entry: &rustix::fd::OwnedFd) -> Result<(TrashView, u64), TrashRefusal> {
    let (_, view, seq) = open_journal(entry)?;
    Ok((view, seq))
}

fn append_and_reload(
    entry: &rustix::fd::OwnedFd,
    record: &TrashRecord,
) -> Result<TrashView, TrashRefusal> {
    let (view, seq) = reload(entry)?;
    append_record(entry, &view, seq, record)?;
    Ok(reload(entry)?.0)
}

fn abort_restore(entry: &rustix::fd::OwnedFd) {
    let _ = fault::scope("restore.abort", || {
        append_and_reload(entry, &TrashRecord::RestoreAborted).and_then(|view| {
            if view.state == TrashState::RestoreAborted {
                append_and_reload(entry, &TrashRecord::Retired).map(|_| ())
            } else {
                Ok(())
            }
        })
    });
}

fn missing_dirs(root: &TrashRoot, components: &[Vec<u8>]) -> Option<Vec<Vec<Vec<u8>>>> {
    let mut current = root.root_fd().try_clone().ok()?;
    let mut prefix: Vec<Vec<u8>> = Vec::new();
    let mut missing = Vec::new();
    for part in components {
        prefix.push(part.clone());
        match open_dir(&current, OsStr::from_bytes(part)) {
            Ok(Some(next)) => current = next,
            Ok(None) => {
                missing.push(prefix.clone());
                for rest in components[prefix.len()..].iter() {
                    prefix.push(rest.clone());
                    missing.push(prefix.clone());
                }
                break;
            }
            Err(_) => return None,
        }
    }
    Some(missing)
}

fn create_missing_dirs(
    root: &TrashRoot,
    components: &[Vec<u8>],
    created: &mut Vec<CreatedDir>,
) -> Result<rustix::fd::OwnedFd, TrashRefusal> {
    let mut current = root
        .root_fd()
        .try_clone()
        .map_err(|_| TrashRefusal::Unavailable)?;
    let mut prefix: Vec<Vec<u8>> = Vec::new();
    for part in components {
        prefix.push(part.clone());
        let name = OsStr::from_bytes(part);
        current = match open_dir(&current, name)? {
            Some(fd) => fd,
            None => {
                let fd = ensure_dir(&current, name)?;
                let stat = fstat(&fd).map_err(|_| TrashRefusal::Unavailable)?;
                created.push(CreatedDir {
                    components: prefix.iter().map(|p| PathBytes::from_bytes(p)).collect(),
                    dev: stat.st_dev,
                    ino: stat.st_ino,
                });
                fd
            }
        };
    }
    Ok(current)
}

fn cleanup_verified_dirs(root: &TrashRoot, dirs: &[CreatedDir]) {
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

/// Re-open the published target, prove it is the exact temporary inode and
/// bytes first, then apply metadata on that verified fd. Returns `Ok(true)` only
/// after mode/xattrs/hash survive a fsync and a fresh re-open; `Ok(false)` means
/// the path is absent or does not match this publication (nothing applied).
pub(super) fn complete_published_target(
    parent: &rustix::fd::OwnedFd,
    leaf: &[u8],
    temp: &TempIdentity,
    meta: &TrashMeta,
) -> Result<bool, TrashRefusal> {
    let (fd, stat) = match open_source(parent, leaf) {
        Ok(pair) => pair,
        Err(TrashRefusal::NotFound) => return Ok(false),
        Err(error) => return Err(error),
    };
    let identity_ok = |stat: &rustix::fs::Stat, fd: &rustix::fd::OwnedFd| {
        stat.st_dev == temp.dev
            && stat.st_ino == temp.ino
            && stat.st_size as u64 == temp.size
            && hash_fd(fd).ok().as_ref() == Some(&temp.sha256)
    };
    if !identity_ok(&stat, &fd) {
        return Ok(false);
    }
    fault::scope("restore.metadata", || {
        fault::point("before_apply")?;
        apply_xattrs(&fd, &meta.xattrs)?;
        fault::point("after_xattrs")?;
        fault::point("fchmod.before")?;
        fchmod(&fd, Mode::from_raw_mode(meta.source.mode))
            .map_err(|_| TrashRefusal::Unavailable)?;
        fault::point("fchmod.after")?;
        fault::point("after_mode")?;
        fault::point("metadata_fsync.before")?;
        sync_fd(&fd)?;
        fault::point("metadata_fsync.after")?;
        fault::point("parent_fsync.before")?;
        sync_fd(parent)?;
        fault::point("parent_fsync.after")?;
        fault::point("reverify")?;
        let after = fstat(&fd).map_err(|_| TrashRefusal::Unavailable)?;
        if !identity_ok(&after, &fd)
            || (after.st_mode & 0o7777) != meta.source.mode
            || !xattrs_match(&fd, &meta.xattrs, true)
        {
            return Ok(false);
        }
        let (reopened, reopened_stat) = match open_source(parent, leaf) {
            Ok(pair) => pair,
            Err(_) => return Ok(false),
        };
        Ok(identity_ok(&reopened_stat, &reopened)
            && (reopened_stat.st_mode & 0o7777) == meta.source.mode
            && xattrs_match(&reopened, &meta.xattrs, true))
    })
}

pub(super) fn restore(
    root: &TrashRoot,
    entry_id: &str,
    cancel: &CancelFlag,
) -> TrashRestoreOutcome {
    if cancel.is_cancelled() {
        return TrashRestoreOutcome::Refused(TrashRefusal::Cancelled);
    }
    if !root.is_current() || !root_secure(root) {
        return TrashRestoreOutcome::Refused(TrashRefusal::StaleRoot);
    }
    let (_, entries, _, _) = match v1_dirs(root, false) {
        Ok(d) => d,
        Err(e) => return TrashRestoreOutcome::Refused(e),
    };
    let entry = match entry_dir(&entries, entry_id) {
        Ok(fd) => fd,
        Err(e) => return TrashRestoreOutcome::Refused(e),
    };
    if !entry_dir_current(&entries, entry_id, &entry) {
        return TrashRestoreOutcome::Refused(TrashRefusal::Unsafe);
    }
    let view = match reload(&entry) {
        Ok((v, _)) => v,
        Err(e) => return TrashRestoreOutcome::Refused(e),
    };
    if view.meta.data_root.dev != root.identity().dev()
        || view.meta.data_root.ino != root.identity().ino()
    {
        return TrashRestoreOutcome::Refused(TrashRefusal::StaleRoot);
    }
    if !view.restore_allowed() {
        return TrashRestoreOutcome::Refused(match view.state {
            TrashState::NeedsAttention | TrashState::DeleteIntent => TrashRefusal::NeedsAttention,
            _ => TrashRefusal::Busy,
        });
    }
    let payload = match payload_path(&entry) {
        Ok(fd) => fd,
        Err(e) => return TrashRestoreOutcome::NeedsAttention(e),
    };
    let Ok(payload_stat) = fstat(&payload) else {
        return TrashRestoreOutcome::NeedsAttention(TrashRefusal::Unavailable);
    };
    if payload_stat.st_size as u64 != view.meta.payload_len
        || hash_fd(&payload).ok().as_ref() != Some(&view.meta.payload_sha256)
    {
        return TrashRestoreOutcome::NeedsAttention(TrashRefusal::Corrupt);
    }
    let (parent_parts, leaf) = match (
        parts_of(&view.meta.original_parent),
        view.meta.original_leaf.to_bytes(),
    ) {
        (Some(p), Some(l)) => (p, l),
        _ => return TrashRestoreOutcome::Refused(TrashRefusal::Corrupt),
    };
    let planned = match missing_dirs(root, &parent_parts) {
        Some(v) => v,
        None => return TrashRestoreOutcome::Refused(TrashRefusal::Unsafe),
    };
    let temp_name = match random_hex(16) {
        Ok(v) => format!(".nko-trash-restore-{v}").into_bytes(),
        Err(e) => return TrashRestoreOutcome::Refused(e),
    };
    let created_pb: Vec<Vec<PathBytes>> = planned
        .iter()
        .map(|p| p.iter().map(|x| PathBytes::from_bytes(x)).collect())
        .collect();
    let intent = TrashRecord::RestoreIntent {
        parent_components: parent_parts
            .iter()
            .map(|p| PathBytes::from_bytes(p))
            .collect(),
        created_dirs: created_pb.clone(),
        temp_name: PathBytes::from_bytes(&temp_name),
    };
    if let Err(e) = fault::scope("restore.intent", || append_and_reload(&entry, &intent)) {
        return TrashRestoreOutcome::Refused(e);
    }
    let mut created_identities: Vec<CreatedDir> = Vec::new();
    let parent = match create_missing_dirs(root, &parent_parts, &mut created_identities) {
        Ok(fd) => fd,
        Err(e) => {
            cleanup_verified_dirs(root, &created_identities);
            abort_restore(&entry);
            return TrashRestoreOutcome::Refused(e);
        }
    };
    if fault::scope("restore.dirs", || {
        append_and_reload(
            &entry,
            &TrashRecord::RestoreDirsCreated {
                dirs: created_identities.clone(),
            },
        )
    })
    .is_err()
    {
        cleanup_verified_dirs(root, &created_identities);
        abort_restore(&entry);
        return TrashRestoreOutcome::Refused(TrashRefusal::Unavailable);
    }
    if cancel.is_cancelled() {
        cleanup_verified_dirs(root, &created_identities);
        abort_restore(&entry);
        return TrashRestoreOutcome::Refused(TrashRefusal::Cancelled);
    }
    let (temp_fd, mut temp_file) = match fault::scope("restore.temp", || {
        write_new_file(&parent, OsStr::from_bytes(&temp_name))
    }) {
        Ok(v) => v,
        Err(e) => {
            cleanup_verified_dirs(root, &created_identities);
            abort_restore(&entry);
            return TrashRestoreOutcome::Refused(e);
        }
    };
    let write_result = (|| -> Result<TempIdentity, TrashRefusal> {
        let mut src = File::from(payload.try_clone().map_err(|_| TrashRefusal::Unavailable)?);
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 32 * 1024];
        loop {
            let n = src.read(&mut buf).map_err(|_| TrashRefusal::Unavailable)?;
            if n == 0 {
                break;
            }
            temp_file
                .write_all(&buf[..n])
                .map_err(|_| TrashRefusal::Unavailable)?;
            hasher.update(&buf[..n]);
        }
        fault::point("restore.temp_fsync.before")?;
        sync_fd(&temp_fd)?;
        fault::point("restore.temp_fsync.after")?;
        if !file_secure(&temp_fd) {
            return Err(TrashRefusal::Unsafe);
        }
        let out = hasher.finalize();
        let mut array = [0u8; 32];
        array.copy_from_slice(&out);
        let digest = Digest::from_bytes(&array);
        if digest != view.meta.payload_sha256 {
            return Err(TrashRefusal::Corrupt);
        }
        let stat = fstat(&temp_fd).map_err(|_| TrashRefusal::Unavailable)?;
        Ok(TempIdentity {
            dev: stat.st_dev,
            ino: stat.st_ino,
            size: stat.st_size as u64,
            sha256: digest,
        })
    })();
    let temp_identity = match write_result {
        Ok(v) => v,
        Err(e) => {
            drop(temp_file);
            drop(temp_fd);
            let _ = fault::scope("restore.temp_cleanup", || {
                unlink_name(&parent, OsStr::from_bytes(&temp_name)).and_then(|_| sync_fd(&parent))
            });
            abort_restore(&entry);
            cleanup_verified_dirs(root, &created_identities);
            return TrashRestoreOutcome::Refused(e);
        }
    };
    if fault::scope("restore.publishing", || {
        append_and_reload(
            &entry,
            &TrashRecord::RestorePublishing {
                temp: temp_identity.clone(),
            },
        )
    })
    .is_err()
    {
        return TrashRestoreOutcome::Unknown;
    }
    if !root.is_current() || !root_secure(root) || !entry_dir_current(&entries, entry_id, &entry) {
        return TrashRestoreOutcome::Unknown;
    }
    drop(temp_file);
    let renamed = fault::scope("restore.publish_rename", || {
        rename_noreplace(
            &parent,
            OsStr::from_bytes(&temp_name),
            &parent,
            OsStr::from_bytes(&leaf),
        )
    });
    if let Err(e) = renamed {
        if matches!(e, TrashRefusal::Exists) {
            let _ = fault::scope("restore.temp_cleanup", || {
                unlink_name(&parent, OsStr::from_bytes(&temp_name)).and_then(|_| sync_fd(&parent))
            });
            abort_restore(&entry);
            cleanup_verified_dirs(root, &created_identities);
            return TrashRestoreOutcome::Refused(TrashRefusal::Exists);
        }
        return TrashRestoreOutcome::Unknown;
    }
    if fault::scope("restore.publish_fsync", || sync_fd(&parent)).is_err() {
        return TrashRestoreOutcome::Unknown;
    }
    match complete_published_target(&parent, &leaf, &temp_identity, &view.meta) {
        Ok(true) => {}
        Ok(false) => return TrashRestoreOutcome::NeedsAttention(TrashRefusal::NeedsAttention),
        Err(_) => return TrashRestoreOutcome::Unknown,
    }
    if fault::scope("restore.published", || {
        append_and_reload(&entry, &TrashRecord::RestorePublished)
    })
    .is_err()
    {
        return TrashRestoreOutcome::Unknown;
    }
    if !root.is_current() || !root_secure(root) || !entry_dir_current(&entries, entry_id, &entry) {
        return TrashRestoreOutcome::Unknown;
    }
    let removed = match fault::scope("restore.payload_unlink", || {
        unlink_name(&entry, OsStr::new("payload"))
    }) {
        Ok(()) => true,
        Err(TrashRefusal::NotFound) => true,
        Err(_) => false,
    };
    if !removed || fault::scope("restore.payload_fsync", || sync_fd(&entry)).is_err() {
        let _ = append_and_reload(
            &entry,
            &TrashRecord::NeedsAttention {
                reason:
                    "The restored document is safe, but removing its recycle-bin payload failed."
                        .to_owned(),
            },
        );
        return TrashRestoreOutcome::NeedsAttention(TrashRefusal::NeedsAttention);
    }
    if fault::scope("restore.restored", || {
        append_and_reload(&entry, &TrashRecord::Restored)
    })
    .is_err()
    {
        let _ = append_and_reload(
            &entry,
            &TrashRecord::NeedsAttention {
                reason: "The restored document is safe, but recording completion failed."
                    .to_owned(),
            },
        );
        return TrashRestoreOutcome::NeedsAttention(TrashRefusal::NeedsAttention);
    }
    TrashRestoreOutcome::Restored {
        entry_id: entry_id.to_owned(),
    }
}
