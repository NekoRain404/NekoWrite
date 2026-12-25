//! Restore worker and chooser cleanup helpers split from the session opener.

use std::sync::Arc;

use nsh_core::file_dialog::{FileFilter, SaveDialog};

use nekooffice_localization::MessageId;
use nekooffice_platform::save_history::{HistoryReadOutcome, HistoryReadRequest, SaveHistoryPort};
use nekooffice_platform::{
    CancelFlag, MAX_SELECTED_FILE_BYTES, SelectedFilePort, SelectedFileReadOutcome,
    SelectedFileReadPort, SelectedFileReadRequest, SelectedFileTarget, SelectedFileWriteOutcome,
    SelectedFileWriteRequest,
};

use super::note_file_lease::FileWorkerLease;
use super::note_save_history_policy::*;
use super::{NoteKind, NoteUi};
use crate::startup_migration::root_session::HistoryGuard;

pub(super) fn restore_dialog(kind: NoteKind) -> SaveDialog {
    let file_name = match kind {
        NoteKind::Md => "Restored.md",
        NoteKind::Mdx => "Restored.mdx",
    };
    SaveDialog::new()
        .title("Restore history version")
        .button_label("Restore copy")
        .file_name(file_name)
        .filter(FileFilter::new("Markdown", ["md", "mdx"]))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn restore_worker(
    history: &dyn SaveHistoryPort,
    epoch: nekooffice_platform::save_history::HistoryRootEpoch,
    target: SelectedFileTarget,
    source_target: SelectedFileTarget,
    document_key: nekooffice_platform::save_history::HistoryDocumentKey,
    version_id: nekooffice_platform::save_history::HistoryVersionId,
    ticket: u64,
    selected: Arc<dyn SelectedFilePort>,
    read: Arc<dyn SelectedFileReadPort>,
    cancel: CancelFlag,
) -> RestoreWorkerOutcome {
    let read_version = history.read_version(
        &HistoryReadRequest {
            root_epoch: epoch,
            target: source_target,
            document_key,
            version_id,
        },
        &cancel,
    );
    let (bytes, content_fp) = match read_version {
        HistoryReadOutcome::Read {
            bytes,
            content_fingerprint,
            ..
        } => (bytes, content_fingerprint),
        HistoryReadOutcome::NotFound => {
            return RestoreWorkerOutcome::NotStarted {
                expired: true,
                integrity: false,
                too_large: false,
                stale: false,
                failed: false,
            };
        }
        HistoryReadOutcome::IntegrityFailed => {
            return RestoreWorkerOutcome::NotStarted {
                expired: false,
                integrity: true,
                too_large: false,
                stale: false,
                failed: false,
            };
        }
        HistoryReadOutcome::TooLarge => {
            return RestoreWorkerOutcome::NotStarted {
                expired: false,
                integrity: false,
                too_large: true,
                stale: false,
                failed: false,
            };
        }
        HistoryReadOutcome::StaleRoot => {
            return RestoreWorkerOutcome::NotStarted {
                expired: false,
                integrity: false,
                too_large: false,
                stale: true,
                failed: false,
            };
        }
        HistoryReadOutcome::Failed => {
            return RestoreWorkerOutcome::NotStarted {
                expired: false,
                integrity: false,
                too_large: false,
                stale: false,
                failed: true,
            };
        }
    };
    if bytes.len() > MAX_SELECTED_FILE_BYTES {
        return RestoreWorkerOutcome::NotStarted {
            expired: false,
            integrity: false,
            too_large: true,
            stale: false,
            failed: false,
        };
    }
    let request = match SelectedFileWriteRequest::new(target.clone(), bytes.clone(), ticket) {
        Ok(request) => request,
        Err(_) => {
            return RestoreWorkerOutcome::NotCreated {
                target_exists: false,
                cancelled: false,
                failed: true,
            };
        }
    };
    let creation = selected.write_new_file_with_baseline(&request, &cancel);
    if creation.created_baseline().is_none() {
        let outcome = creation.not_created_outcome();
        return RestoreWorkerOutcome::NotCreated {
            target_exists: outcome == Some(SelectedFileWriteOutcome::TargetExists),
            cancelled: outcome == Some(SelectedFileWriteOutcome::Cancelled),
            failed: true,
        };
    }
    let read_request = match SelectedFileReadRequest::new(target.clone(), ticket) {
        Ok(request) => request,
        Err(_) => return RestoreWorkerOutcome::CreatedUnverified,
    };
    match read.read_existing_file(&read_request, &cancel) {
        SelectedFileReadOutcome::Read(snapshot) => {
            if snapshot.bytes() == bytes.as_slice() && snapshot.baseline().content() == &content_fp
            {
                RestoreWorkerOutcome::CreatedVerified {
                    target,
                    baseline: snapshot.baseline().clone(),
                    bytes,
                    content_fingerprint: content_fp.0,
                }
            } else {
                RestoreWorkerOutcome::CreatedMismatch
            }
        }
        _ => RestoreWorkerOutcome::CreatedUnverified,
    }
}

pub(super) fn restore_cleanup_error(
    note: NoteUi,
    ticket: u64,
    lease: FileWorkerLease,
    guard: Box<dyn HistoryGuard>,
    gate: super::note_save_history_policy::HistoryDocumentGate,
    message: MessageId,
) {
    drop(gate);
    drop(guard);
    drop(lease);
    note.file_lease_epoch
        .update(|epoch| *epoch = epoch.wrapping_add(1));
    if note.history_restore_pending.get_untracked() {
        let message = if note.open_ticket.get_untracked() != ticket {
            RESTORE_STALE_SELECTION
        } else {
            message
        };
        note.finish_history_restore_error(message);
    }
}
