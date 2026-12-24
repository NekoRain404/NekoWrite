//! One-entry recovery decisions. The journal is the source of truth;
//! observations only select a row of the frozen table. Every unresolved case
//! persists `NeedsAttention{reason}` and leaves data untouched.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

use nekooffice_storage::trash::{CreatedDir, PathBytes, TrashRecord, TrashState, TrashView};
use rustix::fs::{AtFlags, fstat, unlinkat};

use super::TrashRefusal;
use super::fault;
use super::recover_helpers::{
    append, attention, cleanup_created, cleanup_verified_dirs, original_parent,
    prefix_matches_temp, recover_restore_intent_data, reload, source_matches,
};
use super::root::{
    entry_dir_current, hash_fd, identity_matches, open_source, path_exists_stat, payload_path,
    root_secure, sync_fd, unlink_name, xattrs_match,
};
use crate::linux_verified_root::trash_file::TrashRoot;

pub(super) enum EntryResult {
    Keep,
    Remove,
    AttentionFailed(TrashRefusal),
}

fn attention_keep(entry: &rustix::fd::OwnedFd, reason: &str) -> EntryResult {
    match attention(entry, reason) {
        Ok(()) => EntryResult::Keep,
        Err(error) => EntryResult::AttentionFailed(error),
    }
}

fn append_abort_and_retire(
    entry: &rustix::fd::OwnedFd,
    scope: &'static str,
) -> Result<(), TrashRefusal> {
    fault::scope(scope, || {
        append(entry, &TrashRecord::RestoreAborted)?;
        let (view, _) = reload(entry)?;
        if view.state == TrashState::RestoreAborted {
            append(entry, &TrashRecord::Retired)?;
        }
        Ok(())
    })
}

pub(super) fn finish_restore(entry: &rustix::fd::OwnedFd) -> EntryResult {
    let removed = match fault::scope("recover.restore.finish", || {
        unlink_name(entry, OsStr::new("payload"))
    }) {
        Ok(()) => fault::scope("recover.restore.finish", || sync_fd(entry)).is_ok(),
        Err(TrashRefusal::NotFound) => true,
        Err(_) => false,
    };
    if !removed {
        return attention_keep(
            entry,
            "The restored document is safe, but removing its recycle-bin payload failed.",
        );
    }
    if fault::scope("recover.restore.finish", || {
        append(entry, &TrashRecord::Restored)
    })
    .is_err()
    {
        return attention_keep(
            entry,
            "The restored document is safe, but recording completion failed.",
        );
    }
    EntryResult::Keep
}

pub(super) fn finish_delete(entry: &rustix::fd::OwnedFd) -> EntryResult {
    let removed = match fault::scope("recover.delete.finish", || {
        unlink_name(entry, OsStr::new("payload"))
    }) {
        Ok(()) => fault::scope("recover.delete.finish", || sync_fd(entry)).is_ok(),
        Err(TrashRefusal::NotFound) => true,
        Err(_) => false,
    };
    if !removed {
        return attention_keep(
            entry,
            "Permanent deletion could not remove the recycle-bin payload.",
        );
    }
    if fault::scope("recover.delete.finish", || {
        append(entry, &TrashRecord::Deleted)
    })
    .is_err()
    {
        return attention_keep(
            entry,
            "Permanent deletion finished removing the payload but could not record it.",
        );
    }
    EntryResult::Keep
}

fn clean_abort_result(
    root: &TrashRoot,
    entry: &rustix::fd::OwnedFd,
    parent: &rustix::fd::OwnedFd,
    temp_name: &[u8],
    created: &[Vec<PathBytes>],
    verified: &[CreatedDir],
    scope: &'static str,
) -> EntryResult {
    let removed = fault::scope(scope, || {
        unlink_name(parent, OsStr::from_bytes(temp_name))?;
        sync_fd(parent)
    });
    if removed.is_err() {
        return attention_keep(entry, "The restore temporary file could not be removed.");
    }
    if verified.is_empty() {
        cleanup_created(root, created);
    } else {
        cleanup_verified_dirs(root, verified);
    }
    if append_abort_and_retire(entry, "recover.restore.abort").is_err() {
        return attention_keep(
            entry,
            "The restore temporary file was removed but aborting could not be recorded.",
        );
    }
    EntryResult::Keep
}

#[allow(clippy::too_many_arguments)]
pub(super) fn recover_entry(
    root: &TrashRoot,
    entries: &rustix::fd::OwnedFd,
    id: &str,
    entry: &rustix::fd::OwnedFd,
    view: &TrashView,
) -> EntryResult {
    let destructive_ok =
        || root.is_current() && root_secure(root) && entry_dir_current(entries, id, entry);
    let Some((parent, leaf)) = original_parent(root, view, false) else {
        return match view.state {
            TrashState::Retired
            | TrashState::Deleted
            | TrashState::RetireAborted
            | TrashState::RestoreAborted
            | TrashState::NeedsAttention
            | TrashState::Initial
            | TrashState::Restored => EntryResult::Keep,
            TrashState::DeleteIntent => finish_delete(entry),
            TrashState::RestorePublished => finish_restore(entry),
            _ => attention_keep(entry, "The original parent folder is no longer available."),
        };
    };
    match view.state {
        TrashState::Captured => {
            if source_matches(&parent, &leaf, view) {
                if fault::scope("recover.captured", || {
                    append(entry, &TrashRecord::RetireAborted)
                })
                .is_err()
                {
                    return attention_keep(
                        entry,
                        "The source was not moved, but aborting the capture could not be recorded.",
                    );
                }
                EntryResult::Remove
            } else {
                attention_keep(
                    entry,
                    "The source changed or disappeared before retirement; the captured copy is kept.",
                )
            }
        }
        TrashState::RetireIntent => {
            let Some(q) = view.quarantine.clone() else {
                return attention_keep(
                    entry,
                    "The retire intent does not contain a quarantine name.",
                );
            };
            let q_state = match open_source(&parent, &q) {
                Ok((fd, stat))
                    if identity_matches(&stat, &view.meta.source)
                        && hash_fd(&fd).ok().as_ref() == Some(&view.meta.payload_sha256)
                        && xattrs_match(&fd, &view.meta.xattrs, false) =>
                {
                    Some(true)
                }
                Ok(_) => Some(false),
                Err(TrashRefusal::NotFound) => None,
                Err(_) => Some(false),
            };
            let source_exists = match path_exists_stat(&parent, &leaf) {
                Ok(value) => value.is_some(),
                Err(_) => {
                    return attention_keep(entry, "The source path could not be inspected safely.");
                }
            };
            match (q_state, source_exists) {
                (Some(true), false) => {
                    if !destructive_ok() {
                        return EntryResult::Keep;
                    }
                    let unlinked = fault::scope("recover.retire.quarantine", || {
                        unlink_name(&parent, OsStr::from_bytes(&q))?;
                        sync_fd(&parent)
                    });
                    if unlinked.is_err() {
                        return attention_keep(
                            entry,
                            "The verified quarantine copy could not be unlinked.",
                        );
                    }
                    if fault::scope("recover.retire.retired", || {
                        append(entry, &TrashRecord::Retired)
                    })
                    .is_err()
                    {
                        return attention_keep(
                            entry,
                            "The source was retired but the journal could not record it.",
                        );
                    }
                    EntryResult::Keep
                }
                (None, false) => {
                    if fault::scope("recover.retire.retired", || {
                        append(entry, &TrashRecord::Retired)
                    })
                    .is_err()
                    {
                        return attention_keep(
                            entry,
                            "The source was already retired but the journal could not record it.",
                        );
                    }
                    EntryResult::Keep
                }
                (None, true) => {
                    if source_matches(&parent, &leaf, view) {
                        if fault::scope("recover.retire.abort", || {
                            append(entry, &TrashRecord::RetireAborted)
                        })
                        .is_err()
                        {
                            return attention_keep(
                                entry,
                                "The source was not moved and the aborted state could not be recorded.",
                            );
                        }
                        // The redundant capture is not a committed trash entry.
                        EntryResult::Remove
                    } else {
                        attention_keep(entry, "The source changed while retirement was pending.")
                    }
                }
                (Some(false), _) => attention_keep(
                    entry,
                    "The quarantine copy failed identity or content verification; it was left untouched.",
                ),
                (Some(true), true) => attention_keep(
                    entry,
                    "Both the source and a verified quarantine copy exist; neither was deleted.",
                ),
            }
        }
        TrashState::RetireMismatch => attention_keep(
            entry,
            "The quarantine copy did not match the source when retirement was interrupted.",
        ),
        TrashState::Retired | TrashState::Initial | TrashState::Restored | TrashState::Deleted => {
            EntryResult::Keep
        }
        TrashState::RestoreIntent => {
            let (temp_name, created) = match recover_restore_intent_data(entry) {
                Ok(v) => v,
                Err(_) => {
                    return attention_keep(
                        entry,
                        "The restore intent is incomplete or unreadable.",
                    );
                }
            };
            if prefix_matches_temp(entry, &parent, &temp_name, view) {
                if !created.is_empty() {
                    // RestoreIntent only planned these directories; the
                    // identity record is appended as RestoreDirsCreated.
                    return attention_keep(
                        entry,
                        "The restore created directories without recorded identities; nothing was removed.",
                    );
                }
                clean_abort_result(
                    root,
                    entry,
                    &parent,
                    &temp_name,
                    &created,
                    &[],
                    "recover.restore.intent",
                )
            } else {
                attention_keep(
                    entry,
                    "The restore temporary file is missing, unverified, or no longer matches this attempt.",
                )
            }
        }
        TrashState::RestoreDirs => {
            let (temp_name, created) = match recover_restore_intent_data(entry) {
                Ok(v) => v,
                Err(_) => {
                    return attention_keep(
                        entry,
                        "The restore directory record is incomplete or unreadable.",
                    );
                }
            };
            if prefix_matches_temp(entry, &parent, &temp_name, view) {
                clean_abort_result(
                    root,
                    entry,
                    &parent,
                    &temp_name,
                    &created,
                    &view.created_dirs,
                    "recover.restore.dirs",
                )
            } else {
                attention_keep(
                    entry,
                    "The restore temporary file is missing or unverified after directories were created.",
                )
            }
        }
        TrashState::RestorePublishing => {
            let Some(temp) = view.published_target_identity.clone() else {
                return attention_keep(entry, "The publishing record has no temporary identity.");
            };
            match super::restore::complete_published_target(&parent, &leaf, &temp, &view.meta) {
                Ok(true) => {
                    if fault::scope("recover.restore.published", || {
                        append(entry, &TrashRecord::RestorePublished)
                    })
                    .is_err()
                    {
                        return attention_keep(
                            entry,
                            "The restored file matches publication but completion could not be recorded.",
                        );
                    }
                    finish_restore(entry)
                }
                Err(_) => attention_keep(
                    entry,
                    "The restored file identity matches publication but its metadata could not be applied and verified.",
                ),
                Ok(false) if path_exists_stat(&parent, &leaf).ok().flatten().is_none() => {
                    let (temp_name, created) = match recover_restore_intent_data(entry) {
                        Ok(v) => v,
                        Err(_) => {
                            return attention_keep(
                                entry,
                                "The publishing target is absent and the restore intent is unreadable.",
                            );
                        }
                    };
                    if prefix_matches_temp(entry, &parent, &temp_name, view) {
                        clean_abort_result(
                            root,
                            entry,
                            &parent,
                            &temp_name,
                            &created,
                            &view.created_dirs,
                            "recover.restore.publishing",
                        )
                    } else {
                        attention_keep(
                            entry,
                            "Neither the restore target nor a verified temporary file exists.",
                        )
                    }
                }
                Ok(false) => attention_keep(
                    entry,
                    "The restore target exists but does not match what this app published.",
                ),
            }
        }
        TrashState::RestorePublished => finish_restore(entry),
        TrashState::DeleteIntent => finish_delete(entry),
        TrashState::RetireAborted => {
            if source_matches(&parent, &leaf, view) {
                EntryResult::Remove
            } else {
                attention_keep(
                    entry,
                    "The source was not moved, but it no longer matches the captured copy.",
                )
            }
        }
        TrashState::RestoreAborted => {
            if let Ok(payload) = payload_path(entry) {
                let ok = fstat(&payload).ok().is_some_and(|stat| {
                    stat.st_size as u64 == view.meta.payload_len
                        && hash_fd(&payload).ok().as_ref() == Some(&view.meta.payload_sha256)
                });
                if ok
                    && fault::scope("recover.restore.aborted", || {
                        append(entry, &TrashRecord::Retired)
                    })
                    .is_ok()
                {
                    return EntryResult::Keep;
                }
            }
            attention_keep(
                entry,
                "The restore was aborted and the retained payload could not be verified.",
            )
        }
        TrashState::NeedsAttention => EntryResult::Keep,
    }
}

pub(super) fn remove_entry_checked(
    entries: &rustix::fd::OwnedFd,
    id: &str,
    entry: &rustix::fd::OwnedFd,
) -> bool {
    fault::scope("recover.cleanup", || {
        let payload = unlink_name(entry, OsStr::new("payload"))
            .map(|()| true)
            .unwrap_or_else(|error| error == TrashRefusal::NotFound);
        let journal = unlink_name(entry, OsStr::new("journal"))
            .map(|()| true)
            .unwrap_or_else(|error| error == TrashRefusal::NotFound);
        let dir = if fault::point("rmdir.before").is_err() {
            false
        } else {
            let removed = unlinkat(entries, id, AtFlags::REMOVEDIR).is_ok();
            let _ = fault::point("rmdir.after");
            removed
        };
        let synced = sync_fd(entries).is_ok();
        payload && journal && dir && synced
    })
}
