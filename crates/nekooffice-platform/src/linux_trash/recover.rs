//! Recovery sweep executed before listing and every action. The port holds the
//! single-root barrier for the whole sweep, so no entry is skipped.

use std::ffi::OsStr;

use nekooffice_storage::trash::TrashState;
use rustix::fs::{AtFlags, unlinkat};

use super::fault;
use super::recover_entry::{EntryResult, recover_entry, remove_entry_checked};
use super::recover_helpers::attention;
use super::root::{
    entry_dir, entry_dir_current, list_names, open_dir, open_journal, root_secure, sync_fd,
    unlink_name, v1_dirs,
};
use super::{TrashEntryInfo, TrashListOutcome, TrashRecoverOutcome, TrashRefusal};
use crate::linux_verified_root::trash_file::TrashRoot;

fn remove_entry_with_attention(
    entries: &rustix::fd::OwnedFd,
    id: &str,
    entry: &rustix::fd::OwnedFd,
) -> Result<bool, TrashRefusal> {
    if remove_entry_checked(entries, id, entry) {
        return Ok(true);
    }
    attention(
        entry,
        "The recycle-bin entry folder could not be removed after completion.",
    )?;
    Ok(false)
}

fn collect_staging(staging: &rustix::fd::OwnedFd) -> bool {
    let names = match list_names(staging) {
        Ok(names) => names,
        Err(_) => return false,
    };
    let mut complete = true;
    for name in names {
        fault::scope("recover.staging", || {
            if let Ok(Some(fd)) = open_dir(staging, OsStr::new(&name)) {
                let _ = unlink_name(&fd, OsStr::new("payload"));
                let _ = unlink_name(&fd, OsStr::new("journal"));
            }
            if unlinkat(staging, name.as_str(), AtFlags::REMOVEDIR).is_err() {
                complete = false;
            }
            let _ = sync_fd(staging);
        });
    }
    complete
}

pub(super) fn recover_all_locked(root: &TrashRoot) -> TrashRecoverOutcome {
    if !root.is_current() || !root_secure(root) {
        return TrashRecoverOutcome::Refused(TrashRefusal::StaleRoot);
    }
    let (_, entries, staging, _) = match v1_dirs(root, true) {
        Ok(d) => d,
        Err(e) => return TrashRecoverOutcome::Refused(e),
    };
    let mut pending = !collect_staging(&staging);
    let mut attention_failure: Option<TrashRefusal> = None;
    let names = match list_names(&entries) {
        Ok(names) => names,
        Err(e) => return TrashRecoverOutcome::Refused(e),
    };
    for name in names {
        let Ok(entry) = entry_dir(&entries, &name) else {
            pending = true;
            continue;
        };
        if !entry_dir_current(&entries, &name, &entry) {
            pending = true;
            continue;
        }
        let view = match open_journal(&entry) {
            Ok((_, view, _)) => view,
            Err(_) => {
                pending = true;
                continue;
            }
        };
        match recover_entry(root, &entries, &name, &entry, &view) {
            EntryResult::Remove => match remove_entry_with_attention(&entries, &name, &entry) {
                Ok(true) => {}
                Ok(false) => pending = true,
                Err(error) => {
                    attention_failure.get_or_insert(error);
                    pending = true;
                }
            },
            EntryResult::AttentionFailed(error) => {
                attention_failure.get_or_insert(error);
                pending = true;
            }
            EntryResult::Keep => {
                let Ok((_, updated, _)) = open_journal(&entry) else {
                    pending = true;
                    continue;
                };
                if updated.is_terminal() {
                    match remove_entry_with_attention(&entries, &name, &entry) {
                        Ok(true) => {}
                        Ok(false) => pending = true,
                        Err(error) => {
                            attention_failure.get_or_insert(error);
                            pending = true;
                        }
                    }
                } else if matches!(
                    updated.state,
                    TrashState::NeedsAttention
                        | TrashState::RetireIntent
                        | TrashState::RetireMismatch
                        | TrashState::RestoreIntent
                        | TrashState::RestoreDirs
                        | TrashState::RestorePublishing
                        | TrashState::DeleteIntent
                ) {
                    pending = true;
                }
            }
        }
    }
    if let Some(error) = attention_failure {
        return TrashRecoverOutcome::Refused(error);
    }
    if pending {
        TrashRecoverOutcome::NeedsAttention
    } else {
        TrashRecoverOutcome::Recovered
    }
}

pub(super) fn list_after_recovery_locked(root: &TrashRoot) -> TrashListOutcome {
    if !root.is_current() || !root_secure(root) {
        return TrashListOutcome::Refused(TrashRefusal::StaleRoot);
    }
    if let TrashRecoverOutcome::Refused(e) = recover_all_locked(root) {
        return TrashListOutcome::Refused(e);
    }
    let (_, entries, _, _) = match v1_dirs(root, true) {
        Ok(d) => d,
        Err(e) => return TrashListOutcome::Refused(e),
    };
    let names = match list_names(&entries) {
        Ok(n) => n,
        Err(e) => return TrashListOutcome::Refused(e),
    };
    let mut out = Vec::new();
    for name in names {
        let Ok(entry) = entry_dir(&entries, &name) else {
            continue;
        };
        match open_journal(&entry) {
            Ok((_, view, _)) => {
                if view.meta.data_root.dev != root.identity().dev()
                    || view.meta.data_root.ino != root.identity().ino()
                {
                    continue;
                }
                if view.state.is_listable() || view.state == TrashState::NeedsAttention {
                    out.push(super::entry_info(&name, &view));
                }
            }
            Err(_) => out.push(TrashEntryInfo {
                id: name,
                display_name: "[unreadable recycle bin entry]".to_owned(),
                original_parent: String::new(),
                deleted_at_unix_secs: 0,
                size: 0,
                state: TrashState::NeedsAttention,
                attention: Some(
                    "The recycle bin entry journal is damaged or unreadable.".to_owned(),
                ),
                quarantine_name: None,
                can_restore: false,
                can_delete: false,
            }),
        }
    }
    TrashListOutcome::Listed(out)
}
