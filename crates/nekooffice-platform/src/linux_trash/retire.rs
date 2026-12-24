//! Source retirement. The quarantine name is durably journalled before any
//! irreversible action, then the source is renamed with NOREPLACE, reopened
//! and verified before unlink.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

use super::fault;
use super::root::{
    append_record, entry_dir, entry_dir_current, hash_fd, identity_matches, open_journal,
    open_source, random_hex, rename_noreplace, root_secure, sync_fd, unlink_name, v1_dirs,
    walk_dir, xattrs_match,
};
use super::{TrashCaptured, TrashRefusal, TrashRetireOutcome};
use crate::linux_verified_root::trash_file::TrashRoot;
use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::trash::{
    Digest, PathBytes, SourceIdentity, TrashRecord, TrashState, TrashView,
};

fn path_parts(parts: &[PathBytes]) -> Option<Vec<Vec<u8>>> {
    parts.iter().map(PathBytes::to_bytes).collect()
}

fn source_presence(
    parent: &rustix::fd::OwnedFd,
    leaf: &[u8],
    expected: &SourceIdentity,
    hash: &Digest,
    xattrs: &[nekooffice_storage::trash::TrashXattr],
) -> bool {
    let Ok((fd, stat)) = open_source(parent, leaf) else {
        return false;
    };
    identity_matches(&stat, expected)
        && hash_fd(&fd).ok().as_ref() == Some(hash)
        && xattrs_match(&fd, xattrs, false)
}

fn view_with(view: &TrashView, state: TrashState, quarantine: Option<Vec<u8>>) -> TrashView {
    let mut next = view.clone();
    next.state = state;
    if let Some(quarantine) = quarantine {
        next.quarantine = Some(quarantine);
    }
    next
}

/// Second half of the barrier-held capture/retire transaction. The global
/// recovery sweep already ran before `capture`; rerunning it here would treat
/// this live `Captured` entry as an uncommitted crash leftover.
pub(super) fn retire(
    root: &TrashRoot,
    captured: TrashCaptured,
    cancel: &CancelFlag,
) -> TrashRetireOutcome {
    if cancel.is_cancelled() {
        return TrashRetireOutcome::Refused(TrashRefusal::Cancelled);
    }
    if !root.is_current() || !root_secure(root) {
        return TrashRetireOutcome::Refused(TrashRefusal::StaleRoot);
    }
    let TrashCaptured {
        root_epoch: _,
        entry_id,
        meta,
        view,
        _lease,
    } = captured;
    if view.state != TrashState::Captured {
        return TrashRetireOutcome::Refused(TrashRefusal::Busy);
    }
    let (parent_parts, leaf) = match (
        path_parts(&meta.original_parent),
        meta.original_leaf.to_bytes(),
    ) {
        (Some(parent), Some(leaf)) => (parent, leaf),
        _ => return TrashRetireOutcome::Refused(TrashRefusal::Corrupt),
    };
    let parent = match walk_dir(root.root_fd(), &parent_parts, false, &mut Vec::new()) {
        Ok(fd) => fd,
        Err(e) => return TrashRetireOutcome::Refused(e),
    };
    let (_, entries, _, _) = match v1_dirs(root, true) {
        Ok(d) => d,
        Err(e) => return TrashRetireOutcome::Refused(e),
    };
    let entry = match entry_dir(&entries, &entry_id) {
        Ok(fd) => fd,
        Err(e) => return TrashRetireOutcome::Refused(e),
    };
    if !entry_dir_current(&entries, &entry_id, &entry) {
        return TrashRetireOutcome::Refused(TrashRefusal::Unsafe);
    }
    let (_, current, seq) = match open_journal(&entry) {
        Ok(v) => v,
        Err(e) => return TrashRetireOutcome::Refused(e),
    };
    if current.state != TrashState::Captured {
        return TrashRetireOutcome::Refused(TrashRefusal::Busy);
    }
    // Verify before writing intent so an already changed source leaves no
    // dangerous intent behind.
    if !source_presence(
        &parent,
        &leaf,
        &meta.source,
        &meta.payload_sha256,
        &meta.xattrs,
    ) {
        return if super::root::path_exists_stat(&parent, &leaf)
            .ok()
            .flatten()
            .is_none()
        {
            TrashRetireOutcome::NeedsAttention(TrashRefusal::NeedsAttention)
        } else {
            TrashRetireOutcome::Refused(TrashRefusal::Changed)
        };
    }
    let mut quarantine = Vec::new();
    for _ in 0..8 {
        let name = match random_hex(16) {
            Ok(v) => format!(".nko-trash-quarantine-{v}"),
            Err(e) => return TrashRetireOutcome::Refused(e),
        };
        if super::root::path_exists_stat(&parent, name.as_bytes())
            .ok()
            .flatten()
            .is_none()
        {
            quarantine = name.into_bytes();
            break;
        }
    }
    if quarantine.is_empty() {
        return TrashRetireOutcome::Refused(TrashRefusal::Exists);
    }
    let intent = TrashRecord::RetireIntent {
        quarantine_name: PathBytes::from_bytes(&quarantine),
        source: meta.source.clone(),
        content_sha256: meta.payload_sha256.clone(),
    };
    if let Err(e) = fault::scope("retire.intent", || {
        append_record(&entry, &current, seq, &intent)
    }) {
        return TrashRetireOutcome::Refused(e);
    }
    let after_intent = view_with(&current, TrashState::RetireIntent, Some(quarantine.clone()));
    if cancel.is_cancelled() {
        return TrashRetireOutcome::Refused(TrashRefusal::Cancelled);
    }
    if !root.is_current() || !root_secure(root) || !entry_dir_current(&entries, &entry_id, &entry) {
        return TrashRetireOutcome::Unknown;
    }
    // Re-check in the same mutable step immediately before the source rename.
    let (source_fd, before) = match open_source(&parent, &leaf) {
        Ok(v) => v,
        Err(_e) => {
            let _ = fault::scope("retire.needs_attention", || {
                append_record(
                    &entry,
                    &after_intent,
                    seq + 1,
                    &TrashRecord::NeedsAttention {
                        reason: "The source changed after the retire intent was recorded."
                            .to_owned(),
                    },
                )
            });
            return TrashRetireOutcome::NeedsAttention(TrashRefusal::NeedsAttention);
        }
    };
    if !identity_matches(&before, &meta.source)
        || hash_fd(&source_fd).ok().as_ref() != Some(&meta.payload_sha256)
        || !xattrs_match(&source_fd, &meta.xattrs, false)
    {
        let _ = fault::scope("retire.needs_attention", || {
            append_record(
                &entry,
                &after_intent,
                seq + 1,
                &TrashRecord::NeedsAttention {
                    reason: "The source changed after the retire intent was recorded.".to_owned(),
                },
            )
        });
        return TrashRetireOutcome::NeedsAttention(TrashRefusal::NeedsAttention);
    }
    drop(source_fd);
    let renamed = fault::scope("retire.quarantine", || {
        rename_noreplace(
            &parent,
            OsStr::from_bytes(&leaf),
            &parent,
            OsStr::from_bytes(&quarantine),
        )
    });
    if let Err(error) = renamed {
        return match error {
            TrashRefusal::Exists => {
                let _ = fault::scope("retire.abort", || {
                    append_record(&entry, &after_intent, seq + 1, &TrashRecord::RetireAborted)
                });
                TrashRetireOutcome::Refused(TrashRefusal::Exists)
            }
            _ => TrashRetireOutcome::Unknown,
        };
    }
    if fault::scope("retire.quarantine", || sync_fd(&parent)).is_err() {
        return TrashRetireOutcome::Unknown;
    }
    let (qfd, qstat) = match open_source(&parent, &quarantine) {
        Ok(v) => v,
        Err(e) => return TrashRetireOutcome::NeedsAttention(e),
    };
    let verified = identity_matches(&qstat, &meta.source)
        && hash_fd(&qfd).ok().as_ref() == Some(&meta.payload_sha256)
        && xattrs_match(&qfd, &meta.xattrs, false);
    if !verified {
        let _ = fault::scope("retire.mismatch", || {
            append_record(&entry, &after_intent, seq + 1, &TrashRecord::RetireMismatch)
        });
        let mismatch = view_with(&after_intent, TrashState::RetireMismatch, None);
        // Put the quarantined name back only when the original is absent; no
        // overwrite is ever attempted.
        if super::root::path_exists_stat(&parent, &leaf)
            .ok()
            .flatten()
            .is_none()
            && fault::scope("retire.restore_source", || {
                rename_noreplace(
                    &parent,
                    OsStr::from_bytes(&quarantine),
                    &parent,
                    OsStr::from_bytes(&leaf),
                )
            })
            .is_ok()
        {
            let _ = fault::scope("retire.restore_source", || sync_fd(&parent));
            let _ = fault::scope("retire.abort", || {
                super::root::append_record(&entry, &mismatch, seq + 2, &TrashRecord::RetireAborted)
            });
            return TrashRetireOutcome::AbortedSourceKept;
        }
        let _ = fault::scope("retire.needs_attention", || {
            super::root::append_record(
                &entry,
                &mismatch,
                seq + 2,
                &TrashRecord::NeedsAttention {
                    reason: "The source or quarantine copy changed while it was being moved."
                        .to_owned(),
                },
            )
        });
        return TrashRetireOutcome::NeedsAttention(TrashRefusal::NeedsAttention);
    }
    drop(qfd);
    if !root.is_current() || !root_secure(root) || !entry_dir_current(&entries, &entry_id, &entry) {
        return TrashRetireOutcome::Unknown;
    }
    if let Err(e) = fault::scope("retire.quarantine", || {
        unlink_name(&parent, OsStr::from_bytes(&quarantine))
    }) {
        return TrashRetireOutcome::NeedsAttention(e);
    }
    if fault::scope("retire.quarantine", || sync_fd(&parent)).is_err() {
        return TrashRetireOutcome::Unknown;
    }
    if fault::scope("retire.retired", || {
        append_record(&entry, &after_intent, seq + 1, &TrashRecord::Retired)
    })
    .is_err()
    {
        return TrashRetireOutcome::Unknown;
    }
    TrashRetireOutcome::Retired
}
