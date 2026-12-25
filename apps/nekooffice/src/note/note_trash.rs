//! Note-side Move to Recycle Bin entry, reservation lifecycle and worker
//! polling. Dialogs live in the private submodule.

mod dialogs;

use std::sync::Arc;

use nekooffice_docs::{ActiveView, CloseAnswer, CloseProgress, OpenId, Revision};
use nekooffice_localization::{Message, MessageId};
use nekooffice_platform::SelectedFileTarget;
use nsh_base::button;
use nsh_core::element::{blocking, spawn};
use nsh_core::prelude::*;

use super::{BORDER, FileWorkerLeaseForTrash, IME_PENDING, NoteUi, PANEL, TEXT};
use crate::selector::text_for;
use crate::trash::copy::TrashMessage;
use crate::trash::service::{MoveStage, MoveWorkerResult, move_once_guarded, reconcile_guarded};

pub(crate) use dialogs::trash_dialogs;

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct TrashReservation {
    pub(crate) open: OpenId,
    pub(crate) revision: Revision,
    pub(crate) generation: u64,
    pub(crate) discard: bool,
    pub(crate) display_name: String,
}

#[derive(Clone, PartialEq)]
pub(crate) struct TrashTarget {
    pub(crate) open: OpenId,
    pub(crate) target: SelectedFileTarget,
    pub(crate) display_name: String,
    pub(crate) dirty: bool,
    pub(crate) revision: Revision,
}

pub(super) fn active_target(note: &NoteUi) -> Option<TrashTarget> {
    note.session.with(|session| {
        let ActiveView::Document(open) = session.workspace.active() else {
            return None;
        };
        let snapshot = session.workspace.snapshot(open)?;
        let tab = session.tabs.get(&open)?;
        let bound = tab.bound_target.as_ref()?;
        Some(TrashTarget {
            open,
            target: bound.target.clone(),
            display_name: tab.raw_title.clone(),
            dirty: snapshot.dirty,
            revision: snapshot.revision,
        })
    })
}

pub(super) fn active_input_pending(note: &NoteUi) -> bool {
    note.view
        .get_untracked()
        .active_doc
        .as_ref()
        .is_some_and(|doc| doc.input_pending)
}

fn outside_root(note: &NoteUi, target: &TrashTarget) -> bool {
    let Some(guard) = note.trash_access.get().acquire() else {
        return true;
    };
    !guard.port().contains_target(&target.target)
}

pub(super) fn move_unavailable_reason(note: &NoteUi) -> Option<TrashMessage> {
    let _ = note.view.get();
    let target = active_target(note)?;
    outside_root(note, &target)
        .then(|| TrashMessage::plain(MessageId::TrashMoveUnavailableOutsideRoot))
}

fn move_button_disabled(note: &NoteUi) -> bool {
    if note.trash_reservation_active()
        || note.trash_working.get()
        || note.trash_loading.get()
        || note.prompt_live()
        || note.open_pending.get()
        || note.save_pending()
        || note.save_copy_pending()
        || note.search_open.get()
        || note.palette_open.get()
        || note.rename_open.get().is_some()
        || note.history_open.get()
        || note.history_restore_pending.get()
    {
        return true;
    }
    let Some(target) = active_target(note) else {
        return true;
    };
    if active_input_pending(note) {
        return true;
    }
    outside_root(note, &target)
}

pub(crate) fn note_trash_button(note: NoteUi) -> impl IntoElement {
    let action = note;
    let snapshot = note.locale_snapshot;
    view()
        .flex_col()
        .gap(px(2.0))
        .child(
            button()
                .test_id("note-trash-open")
                .element_ref(&note.trash_button_ref)
                .disabled(move || {
                    let _ = action.view.get();
                    let _ = action.trash_error.get();
                    let _ = action.trash_reservations.get();
                    let _ = action.trash_loading.get();
                    let _ = action.trash_move_status.get();
                    move_button_disabled(&action)
                })
                .on_press(move || action.open_move_flow())
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(BORDER)
                .bg(PANEL)
                .child(
                    text(move || {
                        TrashMessage::plain(MessageId::TrashMoveOpen).render(&snapshot.get())
                    })
                    .text_size(px(12.0))
                    .text_color(TEXT),
                ),
        )
        .child(when(
            move || move_unavailable_reason(&note).is_some(),
            move || {
                let snapshot = note.locale_snapshot;
                text(move || {
                    move_unavailable_reason(&note)
                        .map(|message| message.render(&snapshot.get()))
                        .unwrap_or_default()
                })
                .test_id("note-trash-reason")
                .text_size(px(11.0))
                .text_color(TEXT)
            },
        ))
        .child(when(
            move || note.trash_error.get().is_some(),
            move || {
                let snapshot = note.locale_snapshot;
                text(move || {
                    note.trash_error
                        .get()
                        .map(|message| message.render(&snapshot.get()))
                        .unwrap_or_default()
                })
                .test_id("note-trash-error")
                .text_size(px(11.0))
                .text_color(TEXT)
            },
        ))
        .child(when(
            move || {
                note.trash_move_status
                    .get()
                    .is_some_and(|status| status.id == MessageId::TrashMoving)
            },
            move || {
                let snapshot = note.locale_snapshot;
                text(move || TrashMessage::plain(MessageId::TrashMoving).render(&snapshot.get()))
                    .test_id("trash-moving")
                    .text_size(px(11.0))
                    .text_color(TEXT)
            },
        ))
        .child(when(
            move || {
                note.trash_move_status
                    .get()
                    .is_some_and(|status| status.id == MessageId::TrashCheckingTitle)
            },
            move || {
                let snapshot = note.locale_snapshot;
                text(move || {
                    note.trash_move_status
                        .get()
                        .map(|status| status.render(&snapshot.get()))
                        .unwrap_or_default()
                })
                .test_id("trash-checking")
                .text_size(px(11.0))
                .text_color(TEXT)
            },
        ))
}

impl NoteUi {
    fn open_move_flow(&self) {
        let _ = self.view.get_untracked();
        if self.trash_reservation_active()
            || self.trash_panel_busy_untracked()
            || self.trash_working.get_untracked()
            || self.prompt_live_untracked()
            || self.open_pending.get_untracked()
            || self.save_pending_untracked()
            || self.save_copy_pending_untracked()
            || self.search_open.get_untracked()
            || self.palette_open.get_untracked()
            || self.rename_open.get_untracked().is_some()
            || self.history_open.get_untracked()
            || self.history_restore_pending.get_untracked()
        {
            return;
        }
        let Some(target) = active_target(self) else {
            self.status.set(Some(self.trash_text(&TrashMessage::plain(
                MessageId::TrashMoveUnavailableOutsideRoot,
            ))));
            return;
        };
        if active_input_pending(self) {
            self.status.set(Some(IME_PENDING.to_owned()));
            return;
        }
        if outside_root(self, &target) {
            self.trash_error.set(Some(TrashMessage::plain(
                MessageId::TrashMoveUnavailableOutsideRoot,
            )));
            return;
        }
        self.trash_error.set(None);
        if target.dirty {
            self.trash_dirty.set(Some(target));
        } else {
            self.trash_confirm_move.set(Some(target));
        }
    }

    pub(super) fn confirm_move_now(&self, expected: &TrashTarget) {
        self.trash_confirm_move.set(None);
        let Some(now) = active_target(self) else {
            self.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashChangedBeforeMove)));
            return;
        };
        if now.open != expected.open || now.revision != expected.revision {
            self.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashChangedBeforeMove)));
            return;
        }
        if now.dirty {
            self.trash_dirty.set(Some(now));
            return;
        }
        if active_input_pending(self) {
            self.status.set(Some(IME_PENDING.to_owned()));
            return;
        }
        self.begin_move_with_reservation(now, false);
    }

    pub(crate) fn save_and_move_now(&self, expected: &TrashTarget) {
        let Some(now) = active_target(self) else {
            self.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashChangedBeforeMove)));
            self.trash_dirty.set(None);
            return;
        };
        if now.open != expected.open || now.revision != expected.revision || !now.dirty {
            self.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashChangedBeforeMove)));
            self.trash_dirty.set(None);
            return;
        }
        if active_input_pending(self) {
            self.status.set(Some(IME_PENDING.to_owned()));
            return;
        }
        if let Some(reason) = self.save_disabled_reason_for_trash_untracked() {
            self.trash_dirty.set(None);
            self.status.set(Some(text_for(
                &self.locale_snapshot.get_untracked(),
                Message::new(reason.message()),
            )));
            return;
        }
        self.trash_dirty.set(None);
        let Some(generation) = self.create_reservation(&now, false) else {
            return;
        };
        let _ = generation;
        self.trash_after_save.set(Some(now));
        self.begin_save_allow_trash();
        if self.save_phase.get_untracked() == super::SavePhase::Idle {
            self.release_trash_reservation();
            self.trash_after_save.set(None);
            self.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashSaveFailed)));
        }
    }

    pub(super) fn discard_and_move_now(&self, expected: &TrashTarget) {
        self.trash_dirty.set(None);
        let Some(now) = active_target(self) else {
            self.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashChangedBeforeMove)));
            return;
        };
        if now.open != expected.open || now.revision != expected.revision {
            self.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashChangedBeforeMove)));
            return;
        }
        if active_input_pending(self) {
            self.status.set(Some(IME_PENDING.to_owned()));
            return;
        }
        self.begin_move_with_reservation(now, true);
    }

    fn begin_move_with_reservation(&self, target: TrashTarget, discard: bool) {
        let Some(generation) = self.create_reservation(&target, discard) else {
            return;
        };
        self.start_move_worker(&target, generation);
    }

    fn create_reservation(&self, target: &TrashTarget, discard: bool) -> Option<u64> {
        if !self.trash_reservations.get_untracked().is_empty() {
            self.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashBusy)));
            return None;
        }
        let generation = self.trash_generation.get_untracked().wrapping_add(1);
        self.trash_generation.set(generation);
        self.trash_reservations.set(vec![TrashReservation {
            open: target.open,
            revision: target.revision,
            generation,
            discard,
            display_name: target.display_name.clone(),
        }]);
        Some(generation)
    }

    fn start_move_worker(&self, target: &TrashTarget, generation: u64) {
        self.trash_error.set(None);
        self.trash_move_status
            .set(Some(TrashMessage::plain(MessageId::TrashMoving)));
        let guard = self.trash_access.get().acquire();
        let lease = Arc::clone(&self.file_lease.get());
        let target = target.target.clone();
        let note = *self;
        let worker = blocking(move || {
            let Some(_lease) = FileWorkerLeaseForTrash::acquire(lease) else {
                return MoveStage::Done(MoveWorkerResult::Failed(TrashMessage::plain(
                    MessageId::TrashBusy,
                )));
            };
            let Some(guard) = guard else {
                return MoveStage::Done(MoveWorkerResult::Failed(TrashMessage::plain(
                    MessageId::TrashMoveUnavailableOutsideRoot,
                )));
            };
            move_once_guarded(guard.as_ref(), target, None)
        });
        self.task_owner.run(move || {
            spawn(async move {
                let stage = worker.await.unwrap_or_else(|_| {
                    MoveStage::Done(MoveWorkerResult::Failed(TrashMessage::plain(
                        MessageId::TrashMoveFailedNothingChanged,
                    )))
                });
                note.handle_move_stage(generation, stage);
            });
        });
    }

    pub(crate) fn handle_move_stage(&self, generation: u64, stage: MoveStage) {
        if !self
            .trash_reservations
            .get_untracked()
            .iter()
            .any(|reservation| reservation.generation == generation)
        {
            return;
        }
        match stage {
            MoveStage::Done(result) => self.apply_move_result(generation, result),
            MoveStage::Reconcile { entry_id, name } => {
                self.trash_move_status.set(Some(TrashMessage::with(
                    MessageId::TrashCheckingTitle,
                    name.clone(),
                )));
                let guard = self.trash_access.get().acquire();
                let note = *self;
                let worker = blocking(move || {
                    let Some(guard) = guard else {
                        return MoveWorkerResult::Failed(TrashMessage::plain(
                            MessageId::TrashMoveRootChanged,
                        ));
                    };
                    reconcile_guarded(guard.as_ref(), entry_id)
                });
                self.task_owner.run(move || {
                    spawn(async move {
                        let result = worker.await.unwrap_or_else(|_| {
                            MoveWorkerResult::Failed(TrashMessage::plain(
                                MessageId::TrashMoveFailedNothingChanged,
                            ))
                        });
                        note.apply_move_result(generation, result);
                    });
                });
            }
        }
    }

    pub(crate) fn apply_move_result(&self, generation: u64, result: MoveWorkerResult) {
        let Some(reservation) = self
            .trash_reservations
            .get_untracked()
            .into_iter()
            .find(|reservation| reservation.generation == generation)
        else {
            return;
        };
        self.release_trash_reservation();
        match result {
            MoveWorkerResult::Moved => {
                self.trash_notice
                    .set(Some(TrashMessage::plain(MessageId::TrashMovedNotice)));
                let state = self.session.with(|session| {
                    session
                        .workspace
                        .snapshot(reservation.open)
                        .map(|snapshot| (snapshot.revision, snapshot.dirty))
                });
                let still_current = state.is_some_and(|(revision, dirty)| {
                    revision == reservation.revision && (reservation.discard || !dirty)
                });
                if still_current {
                    let closed = self.session.with(|session| {
                        if reservation.discard {
                            match session.workspace.begin_close(reservation.open) {
                                CloseProgress::Prompt(prompt) => matches!(
                                    session.workspace.answer_close(
                                        prompt.token,
                                        nekooffice_docs::CloseDecision::Discard
                                    ),
                                    CloseAnswer::Progress(CloseProgress::Done(_))
                                ),
                                CloseProgress::Done(_) => true,
                                _ => false,
                            }
                        } else {
                            matches!(
                                session.workspace.begin_close(reservation.open),
                                CloseProgress::Done(_)
                            )
                        }
                    });
                    if closed {
                        self.sync();
                    } else {
                        self.trash_error
                            .set(Some(TrashMessage::plain(MessageId::TrashTabKept)));
                    }
                } else {
                    self.trash_error
                        .set(Some(TrashMessage::plain(MessageId::TrashTabKept)));
                }
            }
            MoveWorkerResult::Failed(message) => {
                self.trash_error.set(Some(message));
            }
        }
    }

    fn release_trash_reservation(&self) {
        self.trash_reservations.set(Vec::new());
        self.trash_move_status.set(None);
    }

    pub(crate) fn poll_trash_after_save(&self) {
        let Some(target) = self.trash_after_save.get_untracked() else {
            return;
        };
        if self.save_phase.get_untracked() != super::SavePhase::Result {
            return;
        }
        self.trash_after_save.set(None);
        let state = self.session.with(|session| {
            session
                .workspace
                .snapshot(target.open)
                .map(|snapshot| (snapshot.revision, snapshot.dirty, snapshot.reconciling))
        });
        let saved = self.save_error.get_untracked().is_none()
            && state.is_some_and(|(revision, dirty, reconciling)| {
                revision == target.revision && !dirty && !reconciling
            });
        if !saved {
            self.release_trash_reservation();
            self.status.set(Some(
                self.trash_text(&TrashMessage::plain(MessageId::TrashSaveFailed)),
            ));
            return;
        }
        let Some(reservation) =
            self.trash_reservations
                .get_untracked()
                .into_iter()
                .find(|reservation| {
                    reservation.open == target.open && reservation.revision == target.revision
                })
        else {
            self.trash_error
                .set(Some(TrashMessage::plain(MessageId::TrashChangedBeforeMove)));
            return;
        };
        self.start_move_worker(&target, reservation.generation);
    }

    pub(crate) fn begin_save_allow_trash(&self) {
        self.begin_save_inner(true);
    }

    pub(crate) fn trash_reservation_active(&self) -> bool {
        !self.trash_reservations.get_untracked().is_empty()
    }

    pub(crate) fn trash_panel_busy(&self) -> bool {
        self.trash_loading.get() || self.trash_working.get()
    }

    pub(crate) fn trash_panel_busy_untracked(&self) -> bool {
        self.trash_loading.get_untracked() || self.trash_working.get_untracked()
    }

    #[allow(dead_code)]
    pub(crate) fn trash_reservation_blocks(&self, open: OpenId) -> bool {
        self.trash_reservations
            .get_untracked()
            .iter()
            .any(|reservation| reservation.open == open)
    }
}
