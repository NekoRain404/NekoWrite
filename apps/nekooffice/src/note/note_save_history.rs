//! Save-history panel loading, selection, explicit confirmation and restore.

use nsh_core::element::{blocking, spawn};

use nekooffice_platform::CancelFlag;
use nekooffice_platform::save_history::{
    HistoryListOutcome, HistoryListRequest, HistoryReconcileOutcome, HistoryReconcileRequest,
    HistoryVersionSummary,
};

use super::NoteUi;
use super::note_file_lease::FileWorkerLease;
use super::note_save_history_policy::*;

const HISTORY_TICKET_EXHAUSTED: &str =
    "Could not start history operation because the in-memory ticket is exhausted.";

impl NoteUi {
    pub(crate) fn save_history_disabled_reason(&self) -> Option<&'static str> {
        if self.prompt_live() {
            return Some(HISTORY_REASON_PROMPT);
        }
        if self.save_pending() {
            return Some(HISTORY_REASON_SAVE_PENDING);
        }
        if self.open_pending.get() {
            return Some(HISTORY_REASON_OPEN_PENDING);
        }
        if self.save_copy_pending() {
            return Some(HISTORY_REASON_COPY_PENDING);
        }
        if self.history_restore_pending.get() {
            return Some(HISTORY_REASON_RESTORE_PENDING);
        }
        if self.history_phase.get() == HistoryLoadPhase::Loading {
            return Some(HISTORY_REASON_LOADING);
        }
        if self.file_lease_busy() {
            return Some(HISTORY_REASON_LEASE_BUSY);
        }
        let Some(doc) = self.view.get().active_doc else {
            return Some(HISTORY_REASON_PAGE);
        };
        if !doc.target_bound || !doc.baseline_available {
            return Some(HISTORY_REASON_NO_BINDING);
        }
        if doc.input_pending {
            return Some(HISTORY_REASON_IME);
        }
        if self.rename_open.get().is_some() || self.rename_composing.get() {
            return Some(HISTORY_REASON_RENAME);
        }
        if self.search_open.get() || self.palette_open.get() {
            return Some(HISTORY_REASON_OVERLAY);
        }
        if self.panel_open.get() || self.is_page(nekooffice_docs::Page::Home) {
            return Some(HISTORY_REASON_PAGE);
        }
        None
    }

    pub(crate) fn begin_save_history(&self) {
        if self.trash_reservation_active() {
            self.set_trash_busy_status();
            return;
        }

        if self.save_history_disabled_reason().is_some() {
            return;
        }
        let Some(open) = self
            .session
            .with(|session| session.workspace.active_document())
        else {
            return;
        };
        let Some(binding) = self
            .session
            .with(|session| session.capture_history_binding(open))
        else {
            return;
        };
        self.start_save_history_load(binding);
    }

    fn start_save_history_load(&self, binding: HistorySourceBinding) {
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.history_open.set(true);
            self.history_phase.set(HistoryLoadPhase::Error);
            self.save_history_load_error
                .set(Some(HISTORY_TICKET_EXHAUSTED.to_owned()));
            return;
        };
        self.open_ticket.set(ticket);
        self.invalidate_rename();
        self.history_open.set(true);
        self.history_phase.set(HistoryLoadPhase::Loading);
        let focus_note = *self;
        nsh_core::element::after_render(move || focus_note.history_close_ref.focus());
        self.history_versions.set(Vec::new());
        self.history_selected.set(None);
        self.history_confirm.set(false);
        self.save_history_load_error.set(None);
        self.save_history_status.set(None);
        self.history_restore_error.set(None);
        self.history_binding
            .with(|slot| *slot = Some(binding.clone()));
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.history_phase.set(HistoryLoadPhase::Error);
            self.save_history_load_error
                .set(Some(HISTORY_REASON_LEASE_BUSY.to_owned()));
            return;
        };
        let Some(guard) = self.history_access.get().acquire() else {
            drop(lease);
            self.history_phase.set(HistoryLoadPhase::Unavailable);
            self.save_history_load_error
                .set(Some(HISTORY_UNAVAILABLE_TEXT.to_owned()));
            return;
        };
        let cancel = CancelFlag::new();
        self.history_cancel
            .with(|slot| *slot = Some(cancel.clone()));
        let request_target = binding.target.clone();
        let request_baseline = binding.baseline.clone();
        let epoch = guard.root_epoch();
        // The blocking worker owns both guards until it returns.
        let worker = blocking(move || {
            let _lease = lease;
            let _guard = guard;
            let reconcile = _guard.port().reconcile(
                &HistoryReconcileRequest {
                    root_epoch: epoch,
                    target: request_target.clone(),
                    baseline: request_baseline.clone(),
                },
                &cancel,
            );
            let list = matches!(reconcile, HistoryReconcileOutcome::Reconciled).then(|| {
                _guard.port().list(
                    &HistoryListRequest {
                        root_epoch: epoch,
                        target: request_target,
                        baseline: request_baseline,
                    },
                    &cancel,
                )
            });
            (ticket, (reconcile, list))
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let result = worker.await.map_err(|_| ());
                note.finish_history_load(ticket, result);
            });
        });
    }

    fn finish_history_load(
        &self,
        ticket: u64,
        result: Result<(u64, (HistoryReconcileOutcome, Option<HistoryListOutcome>)), ()>,
    ) {
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        if self.open_ticket.get_untracked() != ticket
            || !self.history_open.get_untracked()
            || self.history_phase.get_untracked() != HistoryLoadPhase::Loading
        {
            return;
        }
        self.history_cancel.with(|slot| {
            let _ = slot.take();
        });
        let (worker_ticket, (reconcile, list)) = match result {
            Ok((worker_ticket, value)) if worker_ticket == ticket => (worker_ticket, value),
            _ => {
                self.history_phase.set(HistoryLoadPhase::Error);
                self.save_history_load_error
                    .set(Some(HISTORY_LOAD_FAILED_TEXT.to_owned()));
                return;
            }
        };
        let _ = worker_ticket;
        match reconcile {
            HistoryReconcileOutcome::Reconciled => {}
            HistoryReconcileOutcome::Unavailable => {
                self.history_phase.set(HistoryLoadPhase::Unavailable);
                self.save_history_load_error
                    .set(Some(HISTORY_UNAVAILABLE_TEXT.to_owned()));
                return;
            }
            HistoryReconcileOutcome::StaleRoot => {
                self.history_phase.set(HistoryLoadPhase::Unavailable);
                self.save_history_load_error
                    .set(Some(HISTORY_UNAVAILABLE_TEXT.to_owned()));
                return;
            }
            HistoryReconcileOutcome::Failed => {
                self.history_phase.set(HistoryLoadPhase::Error);
                self.save_history_load_error
                    .set(Some(HISTORY_LOAD_FAILED_TEXT.to_owned()));
                return;
            }
        }
        match list {
            Some(HistoryListOutcome::Listed(entries)) => {
                self.history_versions.set(entries);
                self.history_phase.set(HistoryLoadPhase::Ready);
                let focus_note = *self;
                nsh_core::element::after_render(move || {
                    focus_note.history_primary_ref.focus();
                });
            }
            Some(HistoryListOutcome::Unavailable) => {
                self.history_phase.set(HistoryLoadPhase::Unavailable);
                self.save_history_load_error
                    .set(Some(HISTORY_UNAVAILABLE_TEXT.to_owned()));
            }
            Some(HistoryListOutcome::StaleRoot) => {
                self.history_phase.set(HistoryLoadPhase::Unavailable);
                self.save_history_load_error
                    .set(Some(HISTORY_UNAVAILABLE_TEXT.to_owned()));
            }
            Some(HistoryListOutcome::Failed) | None => {
                self.history_phase.set(HistoryLoadPhase::Error);
                self.save_history_load_error
                    .set(Some(HISTORY_LOAD_FAILED_TEXT.to_owned()));
            }
        }
    }

    pub(crate) fn retry_save_history(&self) {
        if self.history_restore_pending.get() {
            return;
        }
        let Some(binding) = self.history_binding.with(|slot| slot.clone()) else {
            return;
        };
        if self.save_history_disabled_reason().is_some()
            || self
                .session
                .with(|session| session.capture_history_binding(binding.open))
                .as_ref()
                != Some(&binding)
        {
            self.save_history_load_error
                .set(Some(RESTORE_STALE_SELECTION.to_owned()));
            return;
        }
        self.start_save_history_load(binding);
    }

    pub(crate) fn select_history_entry(&self, index: usize) {
        if self.history_restore_pending.get() || self.history_phase.get() != HistoryLoadPhase::Ready
        {
            return;
        }
        let Some(entry) = self.history_versions.get().get(index).cloned() else {
            return;
        };
        self.history_selected.set(Some(HistorySelection {
            document_key: entry.document_key.clone(),
            version_id: entry.version_id.clone(),
        }));
        self.history_confirm.set(false);
        self.history_restore_error.set(None);
        self.save_history_status.set(None);
    }

    pub(crate) fn selected_history_entry(&self) -> Option<HistoryVersionSummary> {
        let selected = self.history_selected.get()?;
        self.history_versions.get().into_iter().find(|entry| {
            entry.document_key == selected.document_key && entry.version_id == selected.version_id
        })
    }

    pub(crate) fn history_source_matches(&self, open: nekooffice_docs::OpenId) -> bool {
        self.history_binding
            .with(|slot| slot.as_ref().is_some_and(|binding| binding.open == open))
    }

    pub(crate) fn close_save_history(&self) {
        if self.history_close_blocked() {
            return;
        }
        if let Some(cancel) = self.history_cancel.with(|slot| slot.take()) {
            cancel.cancel();
        }
        self.history_open.set(false);
        self.history_phase.set(HistoryLoadPhase::Idle);
        self.history_versions.set(Vec::new());
        self.history_selected.set(None);
        self.history_confirm.set(false);
        self.save_history_load_error.set(None);
        self.save_history_status.set(None);
        self.history_restore_error.set(None);
        self.history_binding.with(|slot| *slot = None);
        let focus_note = *self;
        nsh_core::element::after_render(move || {
            if focus_note.save_history_button_ref.node().is_some() {
                focus_note.save_history_button_ref.focus();
            } else {
                focus_note.focus_active_tab_or_page();
            }
        });
    }
}
