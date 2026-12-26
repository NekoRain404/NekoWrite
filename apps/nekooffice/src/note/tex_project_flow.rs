//! TeX read-only project folder flow: picker, blocking snapshot worker,
//! tracked confirm predicates, atomic failure cleanup and confirm guard.

use std::path::PathBuf;

use nekooffice_docs::{ActiveView, Page};
use nekooffice_localization::MessageId;
use nekooffice_platform::CancelFlag;
use nekooffice_platform::tex_project::TexProjectSnapshotRequest;
use nsh_core::element::{blocking, pick_paths};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;

use super::note_file_lease::FileWorkerLease;
use super::open_disk::{OpenKind, OpenPhase};
use super::tex_project::{
    PreparedTexProject, WorkerFailure, confirm_failure_message, run_project_worker,
};
use super::{NoteError, NoteUi};

pub(crate) fn open_folder_pick_request() -> OpenDialog {
    OpenDialog::folders().multiple(false)
}

fn view_blocks_open(view: &super::NoteView) -> bool {
    view.prompt.is_some()
        || view
            .active_doc
            .as_ref()
            .is_some_and(|doc| doc.input_pending)
        || view
            .active_tex
            .as_ref()
            .is_some_and(|doc| doc.input_pending)
        || view.active_writer.is_some()
}

impl NoteUi {
    pub(crate) fn tex_project_confirm_visible(&self) -> bool {
        let view = self.view.get();
        self.open_pending.get()
            && self.open_kind.get() == Some(OpenKind::TexFolder)
            && self.open_phase.get() == OpenPhase::ConfirmProject
            && !self.panel_open.get()
            && view.active == ActiveView::Page(Page::Home)
            && !view_blocks_open(&view)
            && !self.save_pending()
            && !self.save_copy_pending()
            && !self.history_restore_pending.get()
            && self.trash_reservations.get().is_empty()
            && !self.trash_panel_busy()
            && self.rename_open.get().is_none()
            && !self.rename_composing.get()
            && self.tex_project.with(|ui| ui.has_prepared())
    }

    pub(crate) fn tex_project_confirm_ready(&self) -> bool {
        self.tex_project_confirm_visible()
    }

    /// Shared operation guard kept verbatim for the project confirm flow and
    /// reused by member activation/completion. Does not include Home/navigation.
    pub(crate) fn shared_operation_changed_untracked(&self) -> bool {
        self.prompt_live_untracked()
            || self.panel_open.get_untracked()
            || self.trash_reservation_active()
            || self.trash_panel_busy_untracked()
            || self
                .session
                .with(|session| session.can_begin_open().is_err())
            || self.save_pending_untracked()
            || self.save_copy_pending_untracked()
            || self.history_restore_pending.get_untracked()
            || self.rename_open.get_untracked().is_some()
            || self.rename_composing.get_untracked()
    }

    fn project_state_changed_untracked(&self) -> bool {
        self.view.get_untracked().active != ActiveView::Page(Page::Home)
            || self.shared_operation_changed_untracked()
    }

    fn confirm_context_current_untracked(&self) -> bool {
        self.open_pending.get_untracked()
            && self.open_kind.get_untracked() == Some(OpenKind::TexFolder)
            && self.open_phase.get_untracked() == OpenPhase::ConfirmProject
            && self.tex_project.with(|ui| ui.has_prepared())
            && !self.project_state_changed_untracked()
    }

    pub(crate) fn clear_tex_project_state(&self) {
        let _ = self.tex_project.with(|ui| ui.take_prepared());
        if let Some(cancel) = self.disk_open_cancel.with(|slot| slot.take()) {
            cancel.cancel();
        }
        self.open_pending.set(false);
        self.open_phase.set(OpenPhase::Idle);
        self.open_kind.set(None);
    }

    pub(crate) fn finish_tex_project_failure(&self, id: MessageId) {
        self.clear_tex_project_state();
        self.open_status.set(None);
        self.open_error.set(Some(id));
        self.new_failed.set(false);
        self.status.set(None);
        self.sync();
    }

    pub(crate) fn finish_tex_project_cancelled(&self) {
        self.clear_tex_project_state();
        self.open_status.set(Some(MessageId::TexProjectCancelled));
        self.open_error.set(None);
        self.new_failed.set(false);
        self.status.set(None);
        self.sync();
    }

    pub(crate) fn guard_tex_project_confirm(&self) {
        if self.open_kind.get_untracked() == Some(OpenKind::TexFolder)
            && self.open_phase.get_untracked() == OpenPhase::ConfirmProject
            && !self.confirm_context_current_untracked()
        {
            self.clear_tex_project_state();
        }
    }

    pub(crate) fn begin_open_tex_folder(&self) {
        // A member read owns the global open/lease channel; reject without
        // touching the confirm flow.
        if self.tex_project_member_reading_untracked() {
            return;
        }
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
        self.tex_project.with(|ui| ui.clear_prepared());
        match self.session.with(|session| session.can_begin_open()) {
            Ok(()) => {}
            Err(NoteError::PromptActive) => return,
            Err(NoteError::InputPending(_)) => {
                self.finish_tex_project_failure(MessageId::NoteInputPending);
                return;
            }
            Err(_) => return,
        }
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.finish_tex_project_failure(MessageId::TexOpenExhausted);
            return;
        };
        self.open_ticket.set(ticket);
        self.open_kind.set(Some(OpenKind::TexFolder));
        self.open_phase.set(OpenPhase::DialogPending);
        self.open_pending.set(true);
        let answer = pick_paths(open_folder_pick_request());
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = answer.await;
                note.finish_tex_project_pick(ticket, result);
            });
        });
    }

    pub(crate) fn finish_tex_project_pick(
        &self,
        ticket: u64,
        result: Result<Option<Vec<PathBuf>>, String>,
    ) {
        if self.open_ticket.get_untracked() != ticket
            || !self.open_pending.get_untracked()
            || self.open_kind.get_untracked() != Some(OpenKind::TexFolder)
            || self.open_phase.get_untracked() != OpenPhase::DialogPending
        {
            return;
        }
        if self.project_state_changed_untracked() {
            self.finish_tex_project_failure(MessageId::TexProjectStateChanged);
            return;
        }
        let path = match result {
            Ok(Some(paths)) => {
                if paths.is_empty() {
                    self.finish_tex_project_cancelled();
                    return;
                }
                if paths.len() != 1 {
                    self.finish_tex_project_failure(MessageId::TexProjectPathInvalid);
                    return;
                }
                paths.into_iter().next().expect("one path")
            }
            Ok(None) => {
                self.finish_tex_project_cancelled();
                return;
            }
            Err(_) => {
                self.finish_tex_project_failure(MessageId::NoteDiskDialogUnavailable);
                return;
            }
        };
        let root = match nekooffice_platform::tex_project::TexProjectRootPath::new(
            path.into_os_string(),
        ) {
            Ok(root) => root,
            Err(_) => {
                self.finish_tex_project_failure(MessageId::TexProjectPathInvalid);
                return;
            }
        };
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.finish_tex_project_failure(MessageId::NoteDiskBusy);
            return;
        };
        if TexProjectSnapshotRequest::new(root.clone(), ticket).is_err() {
            self.finish_tex_project_failure(MessageId::TexProjectStateChanged);
            return;
        }
        let cancel = CancelFlag::new();
        self.disk_open_cancel
            .with(|slot| *slot = Some(cancel.clone()));
        self.open_phase.set(OpenPhase::ReadingProject);
        let port = self.tex_project_port.get();
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = run_project_worker(&port, root, ticket, &cancel);
            (ticket, outcome)
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = worker.await.map_err(|_| ());
                note.finish_tex_project_read(ticket, result);
            });
        });
    }

    pub(crate) fn finish_tex_project_read(
        &self,
        ticket: u64,
        result: Result<(u64, Result<PreparedTexProject, WorkerFailure>), ()>,
    ) {
        let current = self.open_ticket.get_untracked() == ticket
            && self.open_pending.get_untracked()
            && self.open_kind.get_untracked() == Some(OpenKind::TexFolder)
            && self.open_phase.get_untracked() == OpenPhase::ReadingProject;
        if !current {
            if self.open_ticket.get_untracked() == ticket
                && (self.open_pending.get_untracked()
                    || self.open_phase.get_untracked() == OpenPhase::ReadingProject)
            {
                self.finish_tex_project_failure(MessageId::TexProjectStateChanged);
            }
            return;
        }
        if self.project_state_changed_untracked() {
            self.finish_tex_project_failure(MessageId::TexProjectStateChanged);
            return;
        }
        let (_, outcome) = match result {
            Err(()) => {
                self.finish_tex_project_failure(MessageId::NoteDiskWorkerPanic);
                return;
            }
            Ok((worker_ticket, outcome)) => {
                if worker_ticket != ticket {
                    self.finish_tex_project_failure(MessageId::NoteDiskWorkerPanic);
                    return;
                }
                (worker_ticket, outcome)
            }
        };
        match outcome {
            Err(WorkerFailure::Cancelled) => self.finish_tex_project_cancelled(),
            Err(WorkerFailure::Message(id)) => self.finish_tex_project_failure(id),
            Ok(prepared) => {
                let _ = self.disk_open_cancel.with(|slot| slot.take());
                self.tex_project.with(|ui| ui.set_prepared(prepared));
                self.open_phase.set(OpenPhase::ConfirmProject);
                self.open_status.set(None);
                self.open_error.set(None);
                self.new_failed.set(false);
                self.clear_feedback();
                self.status.set(None);
                self.sync();
            }
        }
    }

    pub(crate) fn confirm_tex_project(&self) {
        if !self.confirm_context_current_untracked() {
            if self.open_kind.get_untracked() == Some(OpenKind::TexFolder)
                && self.open_phase.get_untracked() == OpenPhase::ConfirmProject
            {
                self.finish_tex_project_failure(MessageId::TexProjectStateChanged);
            }
            return;
        }
        let Some(prepared) = self.tex_project.with(|ui| ui.take_prepared()) else {
            self.finish_tex_project_failure(MessageId::TexProjectStateChanged);
            return;
        };
        if let Some(cancel) = self.disk_open_cancel.with(|slot| slot.take()) {
            cancel.cancel();
        }
        let (baseline, source, binding) = prepared.into_parts();
        match self
            .session
            .with(|session| session.open_tex_project(baseline, source, binding))
        {
            Ok(_) => {
                self.clear_tex_project_state();
                self.open_status.set(None);
                self.open_error.set(None);
                self.new_failed.set(false);
                self.clear_feedback();
                self.status.set(None);
                self.sync();
            }
            Err(error) => self.finish_tex_project_failure(confirm_failure_message(&error)),
        }
    }

    pub(crate) fn cancel_tex_project(&self) {
        if self.confirm_context_current_untracked() {
            self.finish_tex_project_cancelled();
        } else {
            self.guard_tex_project_confirm();
        }
    }
}

pub(crate) fn bind_confirm_guard(note: NoteUi) {
    effect(move || {
        let _ = (
            note.open_pending.get(),
            note.open_kind.get(),
            note.open_phase.get(),
            note.panel_open.get(),
            note.view.get(),
            note.save_phase.get(),
            note.save_copy_phase.get(),
            note.tex_copy.with(|ui| {
                let _ = ui.phase.get();
            }),
            note.trash_reservations.get(),
            note.trash_loading.get(),
            note.trash_working.get(),
            note.history_restore_pending.get(),
            note.rename_open.get(),
            note.rename_composing.get(),
            note.search_open.get(),
            note.palette_open.get(),
            note.history_open.get(),
            note.history_phase.get(),
            note.trash_open.get(),
            note.tex_project_member.with(|ui| {
                let _ = (ui.phase.get(), ui.status.get(), ui.error.get());
            }),
        );
        note.guard_tex_project_confirm();
        note.guard_tex_project_member();
    });
}

#[cfg(test)]
#[path = "tex_project_flow_guard.rs"]
mod tests;
