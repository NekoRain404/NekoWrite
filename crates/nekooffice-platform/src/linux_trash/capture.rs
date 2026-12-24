//! Capture copies bytes from an already-opened source into staging, fsyncs
//! payload and journal, then publishes the entry directory with NOREPLACE.
//! Source removal happens only in `retire`.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::trash::{
    Digest, PathBytes, RootIdentity, TRASH_SCHEMA, TrashMeta, TrashState, TrashView,
};
use rustix::fs::fstat;

use super::barrier::BarrierLease;
use super::fault;
use super::root::{
    create_initial_journal, ensure_dir, file_secure, open_dir, open_source, random_hex,
    read_xattrs, relative_under_root, rename_noreplace, source_identity, sync_fd, unlink_name,
    v1_dirs, walk_dir, write_new_file,
};
use super::{
    TrashCaptureOutcome, TrashCaptureRequest, TrashCaptureUnknown, TrashCaptured, TrashRefusal,
};
use crate::linux_verified_root::trash_file::TrashRoot;
use sha2::{Digest as ShaDigest, Sha256};

fn cleanup_staging(staging: &rustix::fd::OwnedFd, id: &str) {
    fault::scope("capture.cleanup", || {
        if let Ok(Some(stage)) = open_dir(staging, OsStr::new(id)) {
            let _ = unlink_name(&stage, OsStr::new("payload"));
            let _ = unlink_name(&stage, OsStr::new("journal"));
            let _ = unlink_name(staging, OsStr::new(id));
            let _ = sync_fd(staging);
        }
    });
}

pub(super) fn capture(
    root: &TrashRoot,
    request: TrashCaptureRequest,
    cancel: &CancelFlag,
    lease: BarrierLease,
) -> TrashCaptureOutcome {
    let request_epoch = request.root_epoch;
    if cancel.is_cancelled() {
        return TrashCaptureOutcome::Refused(TrashRefusal::Cancelled);
    }
    if !root.is_current() {
        return TrashCaptureOutcome::Refused(TrashRefusal::StaleRoot);
    }
    let (parent_parts, leaf) =
        match relative_under_root(root.root_path(), request.target.as_os_str()) {
            Some(parts) => parts,
            None => return TrashCaptureOutcome::Refused(TrashRefusal::OutsideRoot),
        };
    let parent = match walk_dir(root.root_fd(), &parent_parts, false, &mut Vec::new()) {
        Ok(fd) => fd,
        Err(error) => return TrashCaptureOutcome::Refused(error),
    };
    let (source_fd, before) = match open_source(&parent, &leaf) {
        Ok(pair) => pair,
        Err(error) => return TrashCaptureOutcome::Refused(error),
    };
    let source_id = source_identity(&before);

    let (entries, staging, _) = match v1_dirs(root, true) {
        Ok(d) => (d.1, d.2, d.3),
        Err(error) => return TrashCaptureOutcome::Refused(error),
    };
    let mut id = String::new();
    let mut staging_fd = None;
    for _ in 0..8 {
        let candidate = match random_hex(16) {
            Ok(id) => id,
            Err(error) => return TrashCaptureOutcome::Refused(error),
        };
        match open_dir(&staging, OsStr::new(&candidate)) {
            Ok(Some(_)) => continue,
            Ok(None) => {}
            Err(e) => return TrashCaptureOutcome::Refused(e),
        }
        match ensure_dir(&staging, OsStr::new(&candidate)) {
            Ok(fd) => {
                id = candidate;
                staging_fd = Some(fd);
                break;
            }
            Err(TrashRefusal::Exists) => continue,
            Err(error) => return TrashCaptureOutcome::Refused(error),
        }
    }
    let Some(stage) = staging_fd else {
        return TrashCaptureOutcome::Refused(TrashRefusal::Unavailable);
    };

    let result: Result<TrashMeta, TrashRefusal> = (|| {
        let (payload_fd, mut payload) = write_new_file(&stage, OsStr::new("payload"))?;
        let mut source = File::from(
            source_fd
                .try_clone()
                .map_err(|_| TrashRefusal::Unavailable)?,
        );
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 32 * 1024];
        let mut copied = 0u64;
        loop {
            if cancel.is_cancelled() {
                return Err(TrashRefusal::Cancelled);
            }
            let n = source
                .read(&mut buf)
                .map_err(|_| TrashRefusal::Unavailable)?;
            if n == 0 {
                break;
            }
            payload
                .write_all(&buf[..n])
                .map_err(|_| TrashRefusal::Unavailable)?;
            hasher.update(&buf[..n]);
            copied = copied
                .checked_add(n as u64)
                .ok_or(TrashRefusal::Unavailable)?;
        }
        fault::point("payload.fsync.before")?;
        sync_fd(&payload_fd)?;
        fault::point("payload.fsync.after")?;
        if !file_secure(&payload_fd) {
            return Err(TrashRefusal::Unsafe);
        }
        let after = fstat(&source_fd).map_err(|_| TrashRefusal::Unavailable)?;
        if source_identity(&after) != source_id {
            return Err(TrashRefusal::Changed);
        }
        let xattrs = read_xattrs(&source_fd)?;
        let digest = {
            let out = hasher.finalize();
            let mut array = [0u8; 32];
            array.copy_from_slice(&out);
            Digest::from_bytes(&array)
        };
        let parent_stat = fstat(&parent).map_err(|_| TrashRefusal::Unavailable)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let meta = TrashMeta {
            schema: TRASH_SCHEMA,
            entry_id: id.clone(),
            data_root: RootIdentity {
                dev: root.identity().dev(),
                ino: root.identity().ino(),
            },
            euid: rustix::process::geteuid().as_raw(),
            original_parent: parent_parts
                .iter()
                .map(|p| PathBytes::from_bytes(p))
                .collect(),
            original_leaf: PathBytes::from_bytes(&leaf),
            parent_identity: Some(nekooffice_storage::trash::DirectoryIdentity {
                dev: parent_stat.st_dev,
                ino: parent_stat.st_ino,
            }),
            document_id: request.document_id.clone(),
            display_name: String::from_utf8_lossy(&leaf).into_owned(),
            deleted_at_unix_secs: now,
            source: source_id.clone(),
            payload_len: copied,
            payload_sha256: digest,
            xattrs,
        };
        fault::scope("capture.journal", || {
            create_initial_journal(&stage, &meta, true)
        })?;
        fault::scope("capture.stage", || {
            fault::point("stage.fsync.before")?;
            sync_fd(&stage)?;
            fault::point("stage.fsync.after")
        })?;
        Ok(meta)
    })();
    let meta = match result {
        Ok(meta) => meta,
        Err(TrashRefusal::Cancelled) => {
            cleanup_staging(&staging, &id);
            return TrashCaptureOutcome::Refused(TrashRefusal::Cancelled);
        }
        Err(error) => {
            cleanup_staging(&staging, &id);
            return TrashCaptureOutcome::Refused(error);
        }
    };
    if !root.is_current() {
        cleanup_staging(&staging, &id);
        return TrashCaptureOutcome::Refused(TrashRefusal::StaleRoot);
    }
    let published = fault::scope("capture.publish", || {
        rename_noreplace(&staging, OsStr::new(&id), &entries, OsStr::new(&id))
    });
    if let Err(error) = published {
        cleanup_staging(&staging, &id);
        return TrashCaptureOutcome::Refused(error);
    }
    let unknown = || {
        TrashCaptureOutcome::Unknown(TrashCaptureUnknown {
            entry_id: id.clone(),
            target: request.target.clone(),
            source: meta.source.clone(),
            payload_sha256: meta.payload_sha256.clone(),
        })
    };
    if fault::point("entries.fsync.before").is_err() || sync_fd(&entries).is_err() {
        return unknown();
    }
    if fault::point("entries.fsync.after").is_err() {
        return unknown();
    }
    let view = TrashView {
        meta: meta.clone(),
        state: TrashState::Captured,
        attention: None,
        quarantine: None,
        published_target_identity: None,
        restore_intent: None,
        created_dirs: Vec::new(),
    };
    TrashCaptureOutcome::Captured(TrashCaptured {
        root_epoch: request_epoch,
        entry_id: id,
        meta,
        view,
        _lease: lease,
    })
}
