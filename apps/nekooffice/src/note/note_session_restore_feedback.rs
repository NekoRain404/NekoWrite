//! Restore result handling split from the session opener.

use nekooffice_docs::SaveTargetId;
use nekooffice_localization::MessageId;

use super::note_save_history_policy::*;
use super::note_session_disk::DiskOpenOutcome;
use super::note_session_restore_copy::RestoreOpenFailure;
use super::{CloseBlocked, NoteUi};

impl NoteUi {
    pub(super) fn focus_history_primary(&self) {
        let note = *self;
        nsh_core::element::after_render(move || {
            if note.history_primary_ref.node().is_some() {
                note.history_primary_ref.focus();
            } else if note.history_close_ref.node().is_some() {
                note.history_close_ref.focus();
            }
        });
    }

    pub(super) fn finish_history_restore_error(&self, message: MessageId) {
        if !self.history_restore_pending.get_untracked() {
            return;
        }
        if self.close_blocked.get_untracked() == Some(CloseBlocked::RestoreInFlight) {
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
        self.history_restore_error.set(Some(message));
    }

    pub(super) fn finish_history_restore_worker(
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
        if self.close_blocked.get_untracked() == Some(CloseBlocked::RestoreInFlight) {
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
                        self.history_restore_error.set(Some(RESTORE_OPEN_FAILED));
                        let focus_note = *self;
                        nsh_core::element::after_render(move || {
                            focus_note.history_primary_ref.focus();
                        });
                    }
                }
            }
            RestoreWorkerOutcome::CreatedMismatch => {
                self.history_restore_error
                    .set(Some(RESTORE_READBACK_MISMATCH));
                let focus_note = *self;
                nsh_core::element::after_render(move || focus_note.history_primary_ref.focus());
            }
            RestoreWorkerOutcome::CreatedUnverified => {
                self.history_restore_error
                    .set(Some(RESTORE_READBACK_UNVERIFIED));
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
                    RESTORE_STALE_SELECTION
                } else {
                    let _ = failed;
                    RESTORE_CREATE_FAILED
                };
                self.history_restore_error.set(Some(message));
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
                self.history_restore_error.set(Some(message));
            }
        }
        if self.history_restore_error.get_untracked().is_some() {
            self.focus_history_primary();
        }
    }
}
