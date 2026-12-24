//! Open a verified restored copy as a new bound disk tab. The baseline always
//! comes from the post-create readback snapshot, never from the create call.

use nsh_core::element::{blocking, pick_save_path, spawn};

use nekooffice_docs::{OpenId, SaveTargetId, WriterFormat};
use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, MAX_SELECTED_FILE_BYTES, SelectedFileObjectId,
    SelectedFileReadSnapshot, SelectedFileTarget, SelectedFileTargetError,
};

use super::NoteUi;
use super::note_file_lease::FileWorkerLease;
use super::note_open::parse_disk_markdown;
use super::note_save::save_extension_matches;
use super::note_save_history_policy::HistorySourceBinding;
use super::note_save_history_policy::*;
use super::note_session::NoteSession;
use super::note_session_disk::{DiskOpenFailure, DiskOpenOutcome};
use super::note_session_restore_worker::{restore_cleanup_error, restore_dialog, restore_worker};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RestoreOpenFailure {
    HashMismatch,
    InvalidText,
    TooLarge,
    StateChanged,
    SequenceExhausted,
    Failed,
}

impl NoteSession {
    pub(crate) fn capture_history_binding(&self, open: OpenId) -> Option<HistorySourceBinding> {
        let snapshot = self.workspace.snapshot(open)?;
        let kind = match snapshot.format.writer()? {
            WriterFormat::Md => super::NoteKind::Md,
            WriterFormat::Mdx => super::NoteKind::Mdx,
            _ => return None,
        };
        let bound = self.tabs.get(&open)?.bound_target.as_ref()?;
        if snapshot.target.as_ref() != Some(&bound.target_id) {
            return None;
        }
        let baseline = bound.baseline.clone()?;
        Some(HistorySourceBinding {
            open,
            kind,
            target: bound.target.clone(),
            baseline,
        })
    }

    pub(crate) fn open_restored_copy(
        &mut self,
        target: SelectedFileTarget,
        baseline: CreatedFileBaseline,
        bytes: Vec<u8>,
        content_fingerprint: &str,
        target_id: SaveTargetId,
    ) -> Result<DiskOpenOutcome, RestoreOpenFailure> {
        if baseline.content().0 != content_fingerprint {
            return Err(RestoreOpenFailure::HashMismatch);
        }
        let opened = match parse_disk_markdown(&target, &bytes) {
            Ok(opened) => opened,
            Err(super::note_open::OpenError::TooLarge) => return Err(RestoreOpenFailure::TooLarge),
            Err(super::note_open::OpenError::InvalidText) => {
                return Err(RestoreOpenFailure::InvalidText);
            }
            Err(_) => return Err(RestoreOpenFailure::Failed),
        };
        let object_identity = baseline.identity().clone();
        let object = SelectedFileObjectId::new(object_identity)
            .map_err(|_| RestoreOpenFailure::HashMismatch)?;
        let snapshot = SelectedFileReadSnapshot::new(bytes, object, baseline)
            .map_err(|_| RestoreOpenFailure::HashMismatch)?;
        match self.open_disk_file(opened, target, target_id, snapshot) {
            Ok(outcome) => Ok(outcome),
            Err(DiskOpenFailure::InvalidText) => Err(RestoreOpenFailure::InvalidText),
            Err(DiskOpenFailure::TooLarge) => Err(RestoreOpenFailure::TooLarge),
            Err(DiskOpenFailure::StateChanged) => Err(RestoreOpenFailure::StateChanged),
            Err(DiskOpenFailure::SequenceExhausted) => Err(RestoreOpenFailure::SequenceExhausted),
            Err(DiskOpenFailure::FormatConflict) | Err(DiskOpenFailure::Failed) => {
                Err(RestoreOpenFailure::Failed)
            }
        }
    }
}

impl NoteUi {
    const HISTORY_TICKET_EXHAUSTED: &str =
        "Could not start history operation because the in-memory ticket is exhausted.";

    pub(crate) fn history_restore_disabled_reason(&self) -> Option<&'static str> {
        if !self.history_open.get() {
            return Some(HISTORY_REASON_PAGE);
        }
        if self.prompt_live()
            || self.save_pending()
            || self.open_pending.get()
            || self.save_copy_pending()
            || self.history_restore_pending.get()
            || self.history_phase.get() == HistoryLoadPhase::Loading
            || self.file_lease_busy()
            || self.is_page(nekooffice_docs::Page::Home)
            || self.panel_open.get()
        {
            return Some(HISTORY_REASON_RESTORE_PENDING);
        }
        if self
            .view
            .get()
            .active_doc
            .as_ref()
            .is_some_and(|doc| doc.input_pending)
        {
            return Some(HISTORY_REASON_IME);
        }
        if self.rename_open.get().is_some()
            || self.rename_composing.get()
            || self.search_open.get()
            || self.palette_open.get()
        {
            return Some(HISTORY_REASON_OVERLAY);
        }
        if self.history_selected.get().is_none() {
            return Some(HISTORY_REASON_NO_BINDING);
        }
        None
    }

    pub(crate) fn history_close_blocked(&self) -> bool {
        if !self.history_restore_pending.get_untracked() {
            return false;
        }
        self.close_blocked
            .set(Some(RESTORE_CLOSE_BLOCKED.to_owned()));
        true
    }

    pub(crate) fn begin_history_restore(&self) {
        if self.history_restore_disabled_reason().is_some() {
            return;
        }
        let Some(binding) = self.history_binding.with(|slot| slot.clone()) else {
            return;
        };
        let Some(selected) = self.history_selected.get() else {
            return;
        };
        let Some(summary) = self.selected_history_entry() else {
            self.history_restore_error
                .set(Some(RESTORE_STALE_SELECTION.to_owned()));
            return;
        };
        if summary.bytes_len > MAX_SELECTED_FILE_BYTES as u64 {
            self.history_restore_error
                .set(Some(RESTORE_TOO_LARGE.to_owned()));
            self.focus_history_primary();
            return;
        }
        if summary.requires_confirmation() && !self.history_confirm.get() {
            self.history_confirm.set(true);
            return;
        }
        let current = self
            .session
            .with(|session| session.capture_history_binding(binding.open));
        if current.as_ref() != Some(&binding) {
            self.history_restore_error
                .set(Some(RESTORE_STALE_SELECTION.to_owned()));
            return;
        }
        let Some(ticket) = self.open_ticket.get_untracked().checked_add(1) else {
            self.history_restore_error
                .set(Some(Self::HISTORY_TICKET_EXHAUSTED.to_owned()));
            return;
        };
        let Some(lease) = FileWorkerLease::acquire(self.file_lease.get()) else {
            self.history_restore_error
                .set(Some(RESTORE_BUSY.to_owned()));
            return;
        };
        let Some(guard) = self.history_access.get().acquire() else {
            drop(lease);
            self.file_lease_epoch
                .update(|epoch| *epoch = epoch.wrapping_add(1));
            self.history_restore_error
                .set(Some(HISTORY_UNAVAILABLE_TEXT.to_owned()));
            return;
        };
        let Some(doc_gate) = self
            .history_gates
            .with(|gates| gates.try_acquire(selected.document_key.as_str()))
        else {
            drop(guard);
            drop(lease);
            self.file_lease_epoch
                .update(|epoch| *epoch = epoch.wrapping_add(1));
            self.history_restore_error
                .set(Some(RESTORE_BUSY.to_owned()));
            return;
        };
        self.file_lease_epoch
            .update(|epoch| *epoch = epoch.wrapping_add(1));
        self.open_ticket.set(ticket);
        self.history_restore_pending.set(true);
        self.history_restore_error.set(None);
        self.save_history_status.set(None);
        self.history_confirm.set(false);
        let cancel = CancelFlag::new();
        self.history_cancel
            .with(|slot| *slot = Some(cancel.clone()));
        let kind = binding.kind;
        let dialog = restore_dialog(kind);
        let answer = pick_save_path(dialog);
        let selected_port = self.selected_file.get();
        let read_port = self.selected_file_read.get();
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let answer = answer.await;
                if !note.history_restore_ticket_current(ticket) {
                    restore_cleanup_error(
                        note,
                        ticket,
                        lease,
                        guard,
                        doc_gate,
                        RESTORE_STALE_SELECTION,
                    );
                    return;
                }
                let path = match answer {
                    Ok(Some(path)) => path,
                    Ok(None) => {
                        restore_cleanup_error(
                            note,
                            ticket,
                            lease,
                            guard,
                            doc_gate,
                            RESTORE_CANCELLED,
                        );
                        return;
                    }
                    Err(_) => {
                        restore_cleanup_error(
                            note,
                            ticket,
                            lease,
                            guard,
                            doc_gate,
                            RESTORE_DIALOG_FAILED,
                        );
                        return;
                    }
                };
                let target = match SelectedFileTarget::new(path.into_os_string()) {
                    Ok(target) => target,
                    Err(SelectedFileTargetError::UnsupportedExtension) => {
                        restore_cleanup_error(
                            note,
                            ticket,
                            lease,
                            guard,
                            doc_gate,
                            RESTORE_EXTENSION_TEXT,
                        );
                        return;
                    }
                    Err(_) => {
                        restore_cleanup_error(
                            note,
                            ticket,
                            lease,
                            guard,
                            doc_gate,
                            RESTORE_PATH_INVALID,
                        );
                        return;
                    }
                };
                if !save_extension_matches(kind, &target) {
                    restore_cleanup_error(
                        note,
                        ticket,
                        lease,
                        guard,
                        doc_gate,
                        RESTORE_EXTENSION_TEXT,
                    );
                    return;
                }
                if summary.bytes_len > MAX_SELECTED_FILE_BYTES as u64 {
                    restore_cleanup_error(note, ticket, lease, guard, doc_gate, RESTORE_TOO_LARGE);
                    return;
                }
                if !note.history_restore_context_current(ticket, &binding, &selected) {
                    restore_cleanup_error(
                        note,
                        ticket,
                        lease,
                        guard,
                        doc_gate,
                        RESTORE_STALE_SELECTION,
                    );
                    return;
                }
                let epoch = guard.root_epoch();
                let document_key = selected.document_key.clone();
                let version_id = selected.version_id.clone();
                let source_target = binding.target.clone();
                let cancel = cancel.clone();
                let worker = blocking(move || {
                    let _lease = lease;
                    let _guard = guard;
                    let _gate = doc_gate;
                    restore_worker(
                        _guard.port(),
                        epoch,
                        target,
                        source_target,
                        document_key,
                        version_id,
                        ticket,
                        selected_port,
                        read_port,
                        cancel,
                    )
                });
                let outcome = match worker.await {
                    Ok(outcome) => outcome,
                    Err(_) => RestoreWorkerOutcome::NotStarted {
                        expired: false,
                        integrity: false,
                        too_large: false,
                        stale: false,
                        failed: true,
                    },
                };
                note.file_lease_epoch
                    .update(|epoch| *epoch = epoch.wrapping_add(1));
                note.finish_history_restore_worker(ticket, binding.open, outcome);
            });
        });
    }

    fn history_restore_ticket_current(&self, ticket: u64) -> bool {
        self.open_ticket.get_untracked() == ticket && self.history_restore_pending.get_untracked()
    }

    fn history_restore_context_current(
        &self,
        ticket: u64,
        binding: &HistorySourceBinding,
        selected: &HistorySelection,
    ) -> bool {
        self.history_restore_ticket_current(ticket)
            && self
                .history_binding
                .with(|slot| slot.as_ref() == Some(binding))
            && self.session.with(|session| {
                session.capture_history_binding(binding.open).as_ref() == Some(binding)
            })
            && self.history_selected.get_untracked().as_ref() == Some(selected)
    }

    fn focus_history_primary(&self) {
        let note = *self;
        nsh_core::element::after_render(move || {
            if note.history_primary_ref.node().is_some() {
                note.history_primary_ref.focus();
            } else if note.history_close_ref.node().is_some() {
                note.history_close_ref.focus();
            }
        });
    }

    pub(super) fn finish_history_restore_error(&self, message: &str) {
        if !self.history_restore_pending.get_untracked() {
            return;
        }
        if self.close_blocked.get_untracked().as_deref() == Some(RESTORE_CLOSE_BLOCKED) {
            self.close_blocked.set(None);
        }
        self.history_restore_pending.set(false);
        let focus_note = *self;
        nsh_core::element::after_render(move || {
            if focus_note.history_primary_ref.node().is_some() {
                focus_note.history_primary_ref.focus();
            } else {
                focus_note.history_close_ref.focus();
            }
        });
        self.history_cancel.with(|slot| {
            let _ = slot.take();
        });
        self.history_restore_error.set(Some(message.to_owned()));
    }

    fn finish_history_restore_worker(
        &self,
        ticket: u64,
        source_open: nekooffice_docs::OpenId,
        outcome: RestoreWorkerOutcome,
    ) {
        if self.open_ticket.get_untracked() != ticket
            || !self.history_restore_pending.get_untracked()
        {
            return;
        }
        if self.close_blocked.get_untracked().as_deref() == Some(RESTORE_CLOSE_BLOCKED) {
            self.close_blocked.set(None);
        }
        self.history_restore_pending.set(false);
        self.history_cancel.with(|slot| {
            let _ = slot.take();
        });
        match outcome {
            RestoreWorkerOutcome::CreatedVerified {
                target,
                baseline,
                bytes,
                content_fingerprint,
            } => {
                let target_id = SaveTargetId::new(format!("restore-copy:{ticket}"));
                let opened = self.session.with(|session| {
                    session.open_restored_copy(
                        target,
                        baseline,
                        bytes,
                        &content_fingerprint,
                        target_id,
                    )
                });
                let _ = source_open;
                match opened {
                    Ok(DiskOpenOutcome::Opened) => {
                        self.status.set(Some(RESTORE_SUCCESS.to_owned()));
                        self.history_open.set(false);
                        self.history_phase.set(HistoryLoadPhase::Idle);
                        self.history_versions.set(Vec::new());
                        self.history_selected.set(None);
                        self.history_confirm.set(false);
                        self.save_history_load_error.set(None);
                        self.history_restore_error.set(None);
                        self.history_binding.with(|slot| *slot = None);
                        self.sync();
                        let focus_note = *self;
                        nsh_core::element::after_render(move || {
                            let next = focus_note;
                            nsh_core::element::after_render(move || {
                                next.focus_active_tab_or_page();
                            });
                        });
                    }
                    Ok(DiskOpenOutcome::Activated) | Err(_) => {
                        let _ = RestoreOpenFailure::Failed;
                        self.history_restore_error
                            .set(Some(RESTORE_OPEN_FAILED.to_owned()));
                        let focus_note = *self;
                        nsh_core::element::after_render(move || {
                            focus_note.history_primary_ref.focus();
                        });
                    }
                }
            }
            RestoreWorkerOutcome::CreatedMismatch => {
                self.history_restore_error
                    .set(Some(RESTORE_READBACK_MISMATCH.to_owned()));
                let focus_note = *self;
                nsh_core::element::after_render(move || focus_note.history_primary_ref.focus());
            }
            RestoreWorkerOutcome::CreatedUnverified => {
                self.history_restore_error
                    .set(Some(RESTORE_READBACK_UNVERIFIED.to_owned()));
                let focus_note = *self;
                nsh_core::element::after_render(move || focus_note.history_primary_ref.focus());
            }
            RestoreWorkerOutcome::NotStarted {
                expired,
                integrity,
                too_large,
                stale,
                failed,
            } => {
                let message = if expired {
                    RESTORE_EXPIRED
                } else if integrity {
                    RESTORE_INTEGRITY
                } else if too_large {
                    RESTORE_TOO_LARGE
                } else if stale {
                    RESTORE_BINDING_CHANGED
                } else {
                    let _ = failed;
                    RESTORE_CREATE_FAILED
                };
                self.history_restore_error.set(Some(message.to_owned()));
            }
            RestoreWorkerOutcome::NotCreated {
                target_exists,
                cancelled,
                failed,
            } => {
                let message = if target_exists {
                    RESTORE_TARGET_EXISTS
                } else if cancelled {
                    RESTORE_CANCELLED
                } else {
                    let _ = failed;
                    RESTORE_CREATE_FAILED
                };
                self.history_restore_error.set(Some(message.to_owned()));
            }
        }
        if self.history_restore_error.get_untracked().is_some() {
            self.focus_history_primary();
        }
    }
}
