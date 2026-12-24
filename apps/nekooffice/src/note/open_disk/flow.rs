//! Disk open dialog/read worker flow and all cross-modal state guards.

use std::path::PathBuf;
use std::sync::Arc;

use nekooffice_docs::{ActiveView, Page, SaveTargetId};
use nekooffice_platform::{
    CancelFlag, SelectedFileReadOutcome, SelectedFileReadPort, SelectedFileReadRequest,
    SelectedFileTarget, SelectedFileTargetError,
};
use nsh_core::element::{blocking, pick_paths};
use nsh_core::file_dialog::{FileFilter, OpenDialog};
use nsh_core::prelude::*;

use super::super::note_file_lease::FileWorkerLease;
use super::super::note_open::{OpenError, parse_disk_markdown};
use super::super::note_session_disk::DiskOpenFailure;
use super::super::open_flow::OPEN_CANCELLED_TEXT;
use super::super::{IME_PENDING, NoteError, NoteUi};
use super::{OpenDiskError, OpenKind, OpenPhase};

pub(crate) fn open_disk_pick_request() -> OpenDialog {
    OpenDialog::files()
        .multiple(false)
        .filter(FileFilter::new("Markdown", ["md", "mdx"]))
}

impl NoteUi {
    fn disk_dialog_current(&self, ticket: u64) -> bool {
        self.open_ticket.get_untracked() == ticket
            && self.open_pending.get_untracked()
            && self.open_kind.get_untracked() == Some(OpenKind::DiskFile)
            && self.open_phase.get_untracked() == OpenPhase::DialogPending
    }

    fn disk_read_current(&self, ticket: u64) -> bool {
        self.open_ticket.get_untracked() == ticket
            && self.open_pending.get_untracked()
            && self.open_kind.get_untracked() == Some(OpenKind::DiskFile)
            && self.open_phase.get_untracked() == OpenPhase::ReadingDisk
    }

    fn disk_state_changed(&self) -> bool {
        self.prompt_live_untracked()
            || self.panel_open.get_untracked()
            || self.view.get_untracked().active != ActiveView::Page(Page::Home)
            || self
                .session
                .with(|session| session.can_begin_open().is_err())
            || self.save_copy_pending_untracked()
            || self.save_pending_untracked()
            || self.trash_reservation_active()
    }

    fn reset_disk_open_state(&self) {
        self.open_pending.set(false);
        self.open_phase.set(OpenPhase::Idle);
        self.open_kind.set(None);
        self.disk_open_cancel.with(|slot| {
            let _ = slot.take();
        });
    }

    fn finish_disk_error(&self, error: OpenDiskError) {
        self.reset_disk_open_state();
        self.open_status.set(None);
        self.open_error.set(Some(error.message().to_owned()));
    }

    fn finish_disk_cancelled(&self) {
        self.reset_disk_open_state();
        self.open_error.set(None);
        self.open_status.set(Some(OPEN_CANCELLED_TEXT.to_owned()));
    }

    fn finish_disk_success(&self) {
        self.reset_disk_open_state();
        self.open_status.set(None);
        self.open_error.set(None);
        self.new_failed.set(false);
        self.clear_feedback();
        self.status.set(None);
        self.sync();
    }

    pub(crate) fn begin_open_disk_pick(&self) {
        if self.trash_reservation_active() || self.trash_panel_busy_untracked() {
            self.set_trash_busy_status();
            return;
        }

        if self.prompt_live_untracked()
            || self.history_restore_pending.get_untracked()
            || self.open_pending.get_untracked()
            || self.save_copy_pending_untracked()
            || self.save_pending_untracked()
        {
            return;
        }
        self.invalidate_rename();
        self.clear_save_result();
        self.clear_open_feedback();
        self.open_phase.set(OpenPhase::Idle);
        self.open_kind.set(None);
        self.disk_open_cancel.with(|slot| {
            let _ = slot.take();
        });
        match self.session.with(|session| session.can_begin_open()) {
            Ok(()) => {}
            Err(NoteError::PromptActive) => return,
            Err(NoteError::InputPending(_)) => {
                self.open_error.set(Some(IME_PENDING.to_owned()));
                return;
            }
            Err(_) => return,
        }
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.open_error
                .set(Some(OpenDiskError::TicketExhausted.message().to_owned()));
            return;
        };
        self.open_ticket.set(ticket);
        self.open_kind.set(Some(OpenKind::DiskFile));
        self.open_phase.set(OpenPhase::DialogPending);
        self.open_pending.set(true);
        let answer = pick_paths(open_disk_pick_request());
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = answer.await;
                note.finish_open_disk_dialog(ticket, result);
            });
        });
    }

    pub(crate) fn finish_open_disk_dialog(
        &self,
        ticket: u64,
        result: Result<Option<Vec<PathBuf>>, String>,
    ) {
        if !self.disk_dialog_current(ticket) {
            return;
        }
        if self.disk_state_changed() {
            self.finish_disk_error(OpenDiskError::StateChanged);
            return;
        }
        let path = match result {
            Ok(Some(paths)) => paths.into_iter().next(),
            Ok(None) => None,
            Err(_) => {
                self.finish_disk_error(OpenDiskError::DialogUnavailable);
                return;
            }
        };
        let Some(path) = path else {
            self.finish_disk_cancelled();
            return;
        };
        let target = match SelectedFileTarget::new(path.into_os_string()) {
            Ok(target) => target,
            Err(SelectedFileTargetError::UnsupportedExtension) => {
                self.finish_disk_error(OpenDiskError::Extension);
                return;
            }
            Err(_) => {
                self.finish_disk_error(OpenDiskError::PathInvalid);
                return;
            }
        };
        if let Some(open) = self
            .session
            .with(|session| session.disk_tab_for_path(&target))
        {
            match self.session.with(|session| session.activate(open)) {
                Ok(()) => self.finish_disk_success(),
                Err(_) => self.finish_disk_error(OpenDiskError::StateChanged),
            }
            return;
        }
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.finish_disk_error(OpenDiskError::Busy);
            return;
        };
        let request = match SelectedFileReadRequest::new(target.clone(), ticket) {
            Ok(request) => request,
            Err(_) => {
                self.finish_disk_error(OpenDiskError::Failed);
                return;
            }
        };
        let cancel = CancelFlag::new();
        self.disk_open_cancel
            .with(|slot| *slot = Some(cancel.clone()));
        self.open_phase.set(OpenPhase::ReadingDisk);
        self.clear_open_feedback();
        let port: Arc<dyn SelectedFileReadPort> = self.selected_file_read.get();
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = port.read_existing_file(&request, &cancel);
            (ticket, target, outcome)
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = worker.await.map_err(|_| ());
                note.finish_open_disk_read(ticket, result);
            });
        });
    }

    pub(crate) fn finish_open_disk_read(
        &self,
        ticket: u64,
        result: Result<(u64, SelectedFileTarget, SelectedFileReadOutcome), ()>,
    ) {
        if !self.disk_read_current(ticket) {
            // A result for an older ticket is late from an invalidated or
            // superseded open; never touch the newer pending state, cancel
            // slot, feedback or worker.
            if self.open_ticket.get_untracked() != ticket {
                return;
            }
            // The same ticket still claims a disk open in an inconsistent
            // guard state; fail closed instead of leaving ReadingDisk stuck.
            let disk_pending = self.open_pending.get_untracked()
                && self.open_kind.get_untracked() == Some(OpenKind::DiskFile);
            let reading = self.open_phase.get_untracked() == OpenPhase::ReadingDisk;
            if disk_pending || reading {
                self.finish_disk_error(OpenDiskError::StateChanged);
            }
            return;
        }
        if self.disk_state_changed() {
            self.finish_disk_error(OpenDiskError::StateChanged);
            return;
        }
        let (worker_ticket, target, outcome) = match result {
            Err(()) => {
                self.finish_disk_error(OpenDiskError::WorkerPanic);
                return;
            }
            Ok((worker_ticket, target, outcome)) => (worker_ticket, target, outcome),
        };
        if worker_ticket != ticket {
            self.finish_disk_error(OpenDiskError::WorkerPanic);
            return;
        }
        match outcome {
            SelectedFileReadOutcome::Read(snapshot) => {
                let parsed = match parse_disk_markdown(&target, snapshot.bytes()) {
                    Ok(parsed) => parsed,
                    Err(OpenError::TooLarge) => {
                        self.finish_disk_error(OpenDiskError::TooLarge);
                        return;
                    }
                    Err(OpenError::UnsupportedExtension) => {
                        self.finish_disk_error(OpenDiskError::Extension);
                        return;
                    }
                    Err(OpenError::InvalidText) => {
                        self.finish_disk_error(OpenDiskError::InvalidText);
                        return;
                    }
                    Err(_) => {
                        self.finish_disk_error(OpenDiskError::Failed);
                        return;
                    }
                };
                let target_id = SaveTargetId::new(format!("open-file:{ticket}"));
                let opened = self
                    .session
                    .with(|session| session.open_disk_file(parsed, target, target_id, snapshot));
                match opened {
                    Ok(_) => self.finish_disk_success(),
                    Err(DiskOpenFailure::InvalidText) => {
                        self.finish_disk_error(OpenDiskError::InvalidText)
                    }
                    Err(DiskOpenFailure::TooLarge) => {
                        self.finish_disk_error(OpenDiskError::TooLarge)
                    }
                    Err(DiskOpenFailure::StateChanged) => {
                        self.finish_disk_error(OpenDiskError::StateChanged)
                    }
                    Err(DiskOpenFailure::SequenceExhausted) => {
                        self.finish_disk_error(OpenDiskError::SequenceExhausted)
                    }
                    Err(DiskOpenFailure::FormatConflict) => {
                        self.finish_disk_error(OpenDiskError::FormatConflict)
                    }
                    Err(DiskOpenFailure::Failed) => self.finish_disk_error(OpenDiskError::Failed),
                }
            }
            SelectedFileReadOutcome::Missing => self.finish_disk_error(OpenDiskError::Missing),
            SelectedFileReadOutcome::Unsafe => self.finish_disk_error(OpenDiskError::Unsafe),
            SelectedFileReadOutcome::UnsafePath => {
                self.finish_disk_error(OpenDiskError::UnsafePath)
            }
            SelectedFileReadOutcome::ParentMissing => {
                self.finish_disk_error(OpenDiskError::ParentMissing)
            }
            SelectedFileReadOutcome::ParentNotDirectory => {
                self.finish_disk_error(OpenDiskError::ParentNotDirectory)
            }
            SelectedFileReadOutcome::TooLarge => self.finish_disk_error(OpenDiskError::TooLarge),
            SelectedFileReadOutcome::Changed => self.finish_disk_error(OpenDiskError::Changed),
            SelectedFileReadOutcome::PermissionDenied => {
                self.finish_disk_error(OpenDiskError::Permission)
            }
            SelectedFileReadOutcome::Unsupported => {
                self.finish_disk_error(OpenDiskError::Unsupported)
            }
            SelectedFileReadOutcome::Cancelled => self.finish_disk_cancelled(),
            SelectedFileReadOutcome::Unavailable | SelectedFileReadOutcome::Failed => {
                self.finish_disk_error(OpenDiskError::Failed)
            }
        }
    }
}

#[cfg(test)]
#[path = "flow_tests.rs"]
mod tests;
