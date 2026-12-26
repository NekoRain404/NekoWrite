//! TeX project member row activation: guards, blocking worker, owned
//! Reading-state transitions and scoped feedback for the origin tab.

use nekooffice_docs::{ActiveView, OpenId, OpenResult};
use nekooffice_localization::{Message, MessageId};
use nekooffice_platform::tex_project::TexProjectRelativePath;
use nekooffice_platform::{CancelFlag, SelectedFileTarget};
use nsh_core::element::blocking;
use nsh_core::element::reactive::batch;
use nsh_core::prelude::*;

use super::NoteUi;
use super::note_file_lease::FileWorkerLease;
use super::note_save_history_policy::HistoryLoadPhase;
use super::tex_project::{
    PreparedTexProjectMember, PreparedTexProjectMemberResult, TexProjectBaselineView,
    TexProjectMemberOrigin, TexProjectMemberPhase, member_failure_message,
    project_relative_raw_path, run_project_member_worker,
};
use crate::selector::text_for;

impl NoteUi {
    fn member_ui(&self) -> super::tex_project::TexProjectMemberUi {
        self.tex_project_member.with(|ui| *ui)
    }

    pub(crate) fn tex_project_member_reading_untracked(&self) -> bool {
        self.tex_project_member
            .with(|ui| ui.phase.get_untracked() == TexProjectMemberPhase::Reading)
    }

    pub(crate) fn tex_project_member_pending(&self) -> bool {
        self.tex_project_member
            .with(|ui| ui.phase.get() == TexProjectMemberPhase::Reading)
    }

    pub(crate) fn tex_project_member_reading(&self, open: OpenId) -> bool {
        self.tex_project_member.with(|ui| {
            ui.phase.get() == TexProjectMemberPhase::Reading
                && ui
                    .origin
                    .with(|slot| slot.as_ref().is_some_and(|origin| origin.open() == open))
        })
    }

    pub(crate) fn tex_project_member_error_text(&self, open: OpenId) -> Option<String> {
        let id = self.tex_project_member.with(|ui| {
            if ui.phase.get() != TexProjectMemberPhase::Result {
                return None;
            }
            if ui
                .origin
                .with(|slot| slot.as_ref().is_some_and(|origin| origin.open() == open))
            {
                ui.error.get()
            } else {
                None
            }
        })?;
        Some(text_for(&self.locale_snapshot.get(), Message::new(id)))
    }

    fn member_tab_context_matches(&self, open: OpenId, project: &TexProjectBaselineView) -> bool {
        self.session.with(|session| {
            session.active() == ActiveView::Document(open)
                && session
                    .tex_tabs
                    .get(&open)
                    .and_then(|tab| tab.project.as_ref())
                    .is_some_and(|current| current.ptr_eq(project))
        })
    }

    fn member_origin_active(&self, origin: &TexProjectMemberOrigin) -> bool {
        self.member_tab_context_matches(origin.open(), origin.project())
    }

    fn member_overlay_changed_untracked(&self) -> bool {
        self.open_pending.get_untracked()
            || self.tex_copy_pending_untracked()
            || self.history_open.get_untracked()
            || self.history_phase.get_untracked() != HistoryLoadPhase::Idle
            || self.search_open.get_untracked()
            || self.palette_open.get_untracked()
            || self.trash_open.get_untracked()
    }

    fn member_reading_valid_untracked(&self, origin: &TexProjectMemberOrigin) -> bool {
        self.member_origin_active(origin)
            && origin.project().relative_activatable(origin.relative())
            && !self.shared_operation_changed_untracked()
            && !self.member_overlay_changed_untracked()
    }

    fn member_activation_blocked_untracked(
        &self,
        origin_open: OpenId,
        project: &TexProjectBaselineView,
        relative: &TexProjectRelativePath,
    ) -> bool {
        self.tex_project_member_reading_untracked()
            || self.shared_operation_changed_untracked()
            || self.member_overlay_changed_untracked()
            || !self.member_tab_context_matches(origin_open, project)
            || !project.relative_activatable(relative)
    }

    /// Clears the member record from any phase; `cancel_worker` cancels a
    /// pending flag so a gated worker cannot keep its lease after abort.
    fn clear_member_state(&self, cancel_worker: bool) {
        let ui = self.member_ui();
        if let Some(cancel) = ui.cancel.with(|slot| slot.take())
            && cancel_worker
        {
            cancel.cancel();
        }
        ui.status.set(None);
        ui.error.set(None);
        ui.origin.with(|slot| *slot = None);
        ui.phase.set(TexProjectMemberPhase::Idle);
    }

    fn show_member_result(&self, origin: TexProjectMemberOrigin, error: MessageId) {
        let ui = self.member_ui();
        if let Some(cancel) = ui.cancel.with(|slot| slot.take()) {
            drop(cancel);
        }
        ui.status.set(None);
        ui.error.set(Some(error));
        ui.origin.with(|slot| *slot = Some(origin));
        ui.phase.set(TexProjectMemberPhase::Result);
        self.sync();
    }

    fn write_member_activation_error(
        &self,
        origin_open: OpenId,
        project: TexProjectBaselineView,
        relative: TexProjectRelativePath,
        error: MessageId,
    ) {
        let ticket = self.open_ticket.get_untracked();
        let origin = TexProjectMemberOrigin::new(origin_open, project, relative, ticket);
        self.show_member_result(origin, error);
    }

    /// Shared by guard clear and finish revalidation failure. Cancels the
    /// worker, clears cancel slot/status, and settles Result vs silent Idle.
    /// Caller is responsible for one UI epoch notification.
    fn transition_member_reading_away(&self, origin: &TexProjectMemberOrigin) {
        let ui = self.member_ui();
        if let Some(cancel) = ui.cancel.with(|slot| slot.take()) {
            cancel.cancel();
        }
        ui.status.set(None);
        if self.member_origin_active(origin) {
            ui.origin.with(|slot| *slot = Some(origin.clone()));
            ui.error.set(Some(MessageId::TexProjectMemberStateChanged));
            ui.phase.set(TexProjectMemberPhase::Result);
        } else {
            ui.origin.with(|slot| *slot = None);
            ui.error.set(None);
            ui.phase.set(TexProjectMemberPhase::Idle);
        }
    }

    fn fail_member_reading(&self, origin: TexProjectMemberOrigin, error: MessageId) {
        let ui = self.member_ui();
        if let Some(cancel) = ui.cancel.with(|slot| slot.take()) {
            drop(cancel);
        }
        ui.status.set(None);
        ui.error.set(Some(error));
        ui.origin.with(|slot| *slot = Some(origin));
        ui.phase.set(TexProjectMemberPhase::Result);
        self.sync();
    }

    pub(crate) fn guard_tex_project_member(&self) {
        let phase = self.tex_project_member.with(|ui| ui.phase.get_untracked());
        match phase {
            TexProjectMemberPhase::Idle => {}
            TexProjectMemberPhase::Result => {
                let origin = self
                    .tex_project_member
                    .with(|ui| ui.origin.with(|slot| slot.clone()));
                if origin
                    .as_ref()
                    .is_none_or(|origin| !self.member_origin_active(origin))
                {
                    self.clear_member_state(true);
                }
            }
            TexProjectMemberPhase::Reading => {
                let origin = self
                    .tex_project_member
                    .with(|ui| ui.origin.with(|slot| slot.clone()));
                let Some(origin) = origin else {
                    self.clear_member_state(true);
                    self.file_lease_epoch.update(|v| *v = v.wrapping_add(1));
                    return;
                };
                if self.member_reading_valid_untracked(&origin) {
                    return;
                }
                self.transition_member_reading_away(&origin);
                self.file_lease_epoch.update(|v| *v = v.wrapping_add(1));
            }
        }
    }

    pub(crate) fn activate_tex_project_member_row(
        &self,
        origin_open: OpenId,
        project: TexProjectBaselineView,
        relative: TexProjectRelativePath,
    ) {
        if self.member_activation_blocked_untracked(origin_open, &project, &relative) {
            return;
        }
        let raw = project_relative_raw_path(project.root(), &relative);
        let Ok(target) = SelectedFileTarget::new_tex(raw) else {
            self.write_member_activation_error(
                origin_open,
                project,
                relative,
                MessageId::TexProjectMemberFailed,
            );
            return;
        };
        if let Some(existing) = self
            .session
            .with(|session| session.select_bound_tex_open_for_target(&target))
        {
            if !self
                .session
                .with(|session| session.tex_project_bound_target_matches(existing, &target))
            {
                self.write_member_activation_error(
                    origin_open,
                    project,
                    relative,
                    MessageId::TexProjectMemberStateChanged,
                );
                return;
            }
            self.clear_member_state(true);
            self.activate_tab(existing);
            return;
        }
        let current_ticket = self.open_ticket.get_untracked();
        let Some(next_ticket) = current_ticket.checked_add(1) else {
            self.write_member_activation_error(
                origin_open,
                project,
                relative,
                MessageId::TexOpenExhausted,
            );
            return;
        };
        let origin = TexProjectMemberOrigin::new(
            origin_open,
            project.clone(),
            relative.clone(),
            next_ticket,
        );
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.show_member_result(origin, MessageId::NoteDiskBusy);
            return;
        };
        self.open_ticket.set(next_ticket);
        self.file_lease_epoch.update(|v| *v = v.wrapping_add(1));
        let cancel = CancelFlag::new();
        let ui = self.member_ui();
        ui.cancel.with(|slot| *slot = Some(cancel.clone()));
        ui.origin.with(|slot| *slot = Some(origin));
        ui.status.set(Some(MessageId::TexProjectMemberReading));
        ui.error.set(None);
        ui.phase.set(TexProjectMemberPhase::Reading);
        let port = self.tex_project_port.get();
        let worker = blocking(move || {
            let _lease = lease;
            let outcome = run_project_member_worker(&port, project, relative, next_ticket, &cancel);
            (next_ticket, outcome)
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = worker.await.map_err(|_| ());
                note.finish_tex_project_member_read(next_ticket, result);
            });
        });
    }

    pub(crate) fn finish_tex_project_member_read(
        &self,
        ticket: u64,
        result: PreparedTexProjectMemberResult,
    ) {
        // Async task continuations are not inside an engine event batch; batch
        // notifications so the outline borrow released inside sync() cannot be
        // re-entered by a synchronous subscriber render.
        batch(|| self.finish_tex_project_member_read_inner(ticket, result));
    }

    fn finish_tex_project_member_read_inner(
        &self,
        ticket: u64,
        result: PreparedTexProjectMemberResult,
    ) {
        // UI notification on every finish (including stale ticket/phase),
        // including after the worker's lease has been released by Drop.
        self.file_lease_epoch.update(|v| *v = v.wrapping_add(1));
        let origin = self.tex_project_member.with(|ui| {
            if ui.phase.get_untracked() != TexProjectMemberPhase::Reading {
                return None;
            }
            ui.origin.with(|slot| {
                slot.as_ref()
                    .filter(|origin| origin.ticket() == ticket)
                    .cloned()
            })
        });
        let Some(origin) = origin else {
            return;
        };
        let outcome = match result {
            Ok((worker_ticket, outcome)) => {
                if worker_ticket != ticket {
                    return;
                }
                Some(outcome)
            }
            Err(()) => None,
        };
        // Worker panic also goes through the shared synchronous revalidation
        // so guard-first and finish-first converge on MemberStateChanged.
        if !self.member_reading_valid_untracked(&origin) {
            self.transition_member_reading_away(&origin);
            return;
        }
        match outcome {
            None => self.fail_member_reading(origin, MessageId::NoteDiskWorkerPanic),
            Some(Err(failure)) => self.fail_member_reading(origin, member_failure_message(failure)),
            Some(Ok(prepared)) => self.complete_member_open(origin, prepared),
        }
    }

    fn complete_member_open(
        &self,
        origin: TexProjectMemberOrigin,
        prepared: PreparedTexProjectMember,
    ) {
        let (baseline, title, source, binding) = prepared.into_parts();
        if !baseline.ptr_eq(origin.project()) {
            self.fail_member_reading(origin, MessageId::TexProjectMemberStateChanged);
            return;
        }
        let target = binding.target().clone();
        let result = self
            .session
            .with(|session| session.open_tex_project_member(baseline, title, source, binding));
        match result {
            Ok(_open) => {
                self.clear_member_state(false);
                self.clear_save_result();
                self.finish_active_tab_change();
            }
            Err(super::NoteError::OpenRejected(OpenResult::AlreadyOpen(existing))) => {
                if !self
                    .session
                    .with(|session| session.tex_project_bound_target_matches(existing, &target))
                {
                    self.fail_member_reading(origin, MessageId::TexProjectMemberStateChanged);
                    return;
                }
                match self.session.with(|session| session.activate(existing)) {
                    Ok(()) => {
                        self.clear_member_state(false);
                        self.clear_save_result();
                        self.finish_active_tab_change();
                    }
                    Err(_) => {
                        self.fail_member_reading(origin, MessageId::TexProjectMemberStateChanged);
                    }
                }
            }
            Err(super::NoteError::SequenceExhausted) => {
                self.fail_member_reading(origin, MessageId::TexOpenExhausted);
            }
            Err(_) => {
                self.fail_member_reading(origin, MessageId::TexProjectMemberStateChanged);
            }
        }
    }
}

#[cfg(test)]
#[path = "tex_project_member_guard.rs"]
mod tests;
