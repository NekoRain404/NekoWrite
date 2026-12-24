//! Permanent deletion. DeleteIntent is the commit point: after it is durable
//! there is no Cancel and the entry is no longer restorable.

use std::ffi::OsStr;

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::trash::{TrashRecord, TrashState, TrashView};
use rustix::fs::AtFlags;

use super::fault;
use super::root::{
    append_record, entry_dir, entry_dir_current, open_journal, root_secure, sync_fd, unlink_name,
    v1_dirs,
};
use super::{TrashDeleteOutcome, TrashRefusal};
use crate::linux_verified_root::trash_file::TrashRoot;

fn view_with(view: &TrashView, state: TrashState) -> TrashView {
    let mut next = view.clone();
    next.state = state;
    next
}

pub(super) fn delete_permanently(
    root: &TrashRoot,
    entry_id: &str,
    cancel: &CancelFlag,
) -> TrashDeleteOutcome {
    if !root.is_current() || !root_secure(root) {
        return TrashDeleteOutcome::Refused(TrashRefusal::StaleRoot);
    }
    let (_, entries, _, _) = match v1_dirs(root, false) {
        Ok(d) => d,
        Err(e) => return TrashDeleteOutcome::Refused(e),
    };
    let entry = match entry_dir(&entries, entry_id) {
        Ok(fd) => fd,
        Err(e) => return TrashDeleteOutcome::Refused(e),
    };
    if !entry_dir_current(&entries, entry_id, &entry) {
        return TrashDeleteOutcome::Refused(TrashRefusal::Unsafe);
    }
    let (_, view, seq) = match open_journal(&entry) {
        Ok(v) => v,
        Err(e) => return TrashDeleteOutcome::Refused(e),
    };
    if view.state != TrashState::Retired {
        return TrashDeleteOutcome::Refused(if view.state == TrashState::NeedsAttention {
            TrashRefusal::NeedsAttention
        } else {
            TrashRefusal::Busy
        });
    }
    // Cancellation is accepted only before the durable commit point.
    if cancel.is_cancelled() {
        return TrashDeleteOutcome::Refused(TrashRefusal::Cancelled);
    }
    if fault::scope("delete.intent", || {
        append_record(&entry, &view, seq, &TrashRecord::DeleteIntent)
    })
    .is_err()
    {
        return TrashDeleteOutcome::Refused(TrashRefusal::Unavailable);
    }
    // No Cancel is consulted from here on.
    if !root.is_current() || !root_secure(root) || !entry_dir_current(&entries, entry_id, &entry) {
        return TrashDeleteOutcome::Unknown;
    }
    let removed = match fault::scope("delete.payload", || {
        unlink_name(&entry, OsStr::new("payload"))
    }) {
        Ok(()) => fault::scope("delete.payload", || sync_fd(&entry)).is_ok(),
        Err(TrashRefusal::NotFound) => true,
        Err(_) => false,
    };
    let after_intent = view_with(&view, TrashState::DeleteIntent);
    if !removed {
        let _ = append_record(
            &entry,
            &after_intent,
            seq + 1,
            &TrashRecord::NeedsAttention {
                reason: "Permanent deletion could not remove the recycle-bin payload.".to_owned(),
            },
        );
        return TrashDeleteOutcome::NeedsAttention(TrashRefusal::NeedsAttention);
    }
    if fault::scope("delete.deleted", || {
        append_record(&entry, &after_intent, seq + 1, &TrashRecord::Deleted)
    })
    .is_err()
    {
        let _ = append_record(
            &entry,
            &after_intent,
            seq + 1,
            &TrashRecord::NeedsAttention {
                reason: "Permanent deletion finished removing the payload but could not record it."
                    .to_owned(),
            },
        );
        return TrashDeleteOutcome::NeedsAttention(TrashRefusal::NeedsAttention);
    }
    let after_deleted = view_with(&view, TrashState::Deleted);
    let cleaned = fault::scope("delete.cleanup", || {
        let journal = unlink_name(&entry, OsStr::new("journal"))
            .map(|()| true)
            .unwrap_or_else(|e| e == TrashRefusal::NotFound);
        let removed_dir = if fault::point("rmdir.before").is_err() {
            false
        } else {
            let removed = rustix::fs::unlinkat(&entries, entry_id, AtFlags::REMOVEDIR).is_ok();
            let _ = fault::point("rmdir.after");
            removed
        };
        let synced = sync_fd(&entries).is_ok();
        journal && removed_dir && synced
    });
    if !cleaned {
        let _ = append_record(
            &entry,
            &after_deleted,
            seq + 2,
            &TrashRecord::NeedsAttention {
                reason: "Permanent deletion finished, but its empty recycle-bin folder could not be removed."
                    .to_owned(),
            },
        );
        return TrashDeleteOutcome::NeedsAttention(TrashRefusal::NeedsAttention);
    }
    TrashDeleteOutcome::Deleted {
        entry_id: entry_id.to_owned(),
    }
}
