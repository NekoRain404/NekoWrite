//! Home recycle-bin panel, confirmation dialogs and delete modal. Copy is
//! rendered from structured locale messages at display time.

use std::sync::Arc;

use nekooffice_localization::MessageId;
use nekooffice_platform::trash::{TrashEntryInfo, TrashState};
use nsh_base::button;
use nsh_core::element::{blocking, spawn};
use nsh_core::prelude::*;

use super::copy::{TrashMessage, format_unix_time};
use super::delete_dialog::delete_dialog;
use super::service::{TrashOperation, list_guarded, permanent_delete_guarded, restore_guarded};
use crate::note::{BORDER, FileWorkerLeaseForTrash, NoteUi, PANEL, TEXT};

fn leak(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

pub(crate) fn trash_button(note: NoteUi) -> impl IntoElement {
    let action = note;
    let snapshot = note.locale_snapshot;
    button()
        .test_id("trash-open")
        .element_ref(&note.trash_button_ref)
        .on_press(move || {
            action.trash_open.set(true);
            action.refresh_trash();
        })
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || TrashMessage::plain(MessageId::TrashOpen).render(&snapshot.get()))
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}

fn needs_attention(entry: &TrashEntryInfo) -> bool {
    entry.state == TrashState::NeedsAttention || (!entry.can_restore && !entry.can_delete)
}

fn entry_row(note: NoteUi, entry: TrashEntryInfo) -> impl IntoElement {
    let action = note;
    let snapshot = note.locale_snapshot;
    let id = entry.id.clone();
    let display_name = entry.display_name.clone();
    let attention = needs_attention(&entry);
    let can_restore = entry.can_restore;
    let can_delete = entry.can_delete;
    let attention_message = if attention {
        Some(match entry.attention.clone() {
            Some(reason) => TrashMessage::with(MessageId::TrashNeedsAttentionReason, reason),
            None => TrashMessage::plain(MessageId::TrashNeedsAttentionGeneric),
        })
    } else {
        None
    };
    let quarantine_message = if attention {
        entry
            .quarantine_name
            .clone()
            .map(|name| TrashMessage::with(MessageId::TrashQuarantine, name))
    } else {
        None
    };
    let has_quarantine = quarantine_message.is_some();
    let unreadable = entry.display_name == "[unreadable recycle bin entry]";
    let row_id = leak(format!("trash-row-{id}"));
    let restore_test = leak(format!("trash-restore-{id}"));
    let delete_test = leak(format!("trash-delete-{id}"));
    let attention_test = leak(format!("trash-attention-{id}"));
    let restore_id = id.clone();
    let restore_name = display_name.clone();
    let delete_id = id.clone();
    let delete_name = display_name.clone();
    let parent = entry.original_parent.clone();
    let size = entry.size;
    let deleted_at = entry.deleted_at_unix_secs;
    let restore_message = TrashMessage::plain(MessageId::TrashRestoreLabel);
    let delete_message = TrashMessage::plain(MessageId::TrashDeleteConfirm);
    let name_text = if unreadable { None } else { Some(display_name) };
    view()
        .test_id(row_id)
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            text(move || match &name_text {
                Some(name) => name.clone(),
                None => {
                    TrashMessage::plain(MessageId::TrashUnreadableEntryName).render(&snapshot.get())
                }
            })
            .text_size(px(13.0))
            .text_color(TEXT),
        )
        .child(
            text(move || {
                let snapshot = snapshot.get();
                let bytes = TrashMessage::with(MessageId::TrashRowBytes, size.to_string())
                    .render(&snapshot);
                let deleted =
                    TrashMessage::with(MessageId::TrashRowDeletedAt, format_unix_time(deleted_at))
                        .render(&snapshot);
                format!("{parent} · {bytes} · {deleted}")
            })
            .text_size(px(11.0))
            .text_color(TEXT),
        )
        .child(
            button()
                .test_id(restore_test)
                .disabled(move || {
                    action.trash_working.get() || action.trash_loading.get() || !can_restore
                })
                .on_press(move || action.perform_trash_restore(&restore_id, &restore_name))
                .child(
                    text(move || restore_message.render(&snapshot.get()))
                        .text_size(px(12.0))
                        .text_color(TEXT),
                ),
        )
        .child(
            button()
                .test_id(delete_test)
                .disabled(move || {
                    action.trash_working.get() || action.trash_loading.get() || !can_delete
                })
                .on_press(move || {
                    action.trash_confirm_delete.set(Some(delete_id.clone()));
                    action.trash_delete_name.set(Some(delete_name.clone()));
                })
                .child(
                    text(move || delete_message.render(&snapshot.get()))
                        .text_size(px(12.0))
                        .text_color(TEXT),
                ),
        )
        .child(
            view()
                .flex_col()
                .gap(px(2.0))
                .child(when(
                    move || attention,
                    move || {
                        let snapshot = note.locale_snapshot;
                        let message = attention_message.clone();
                        text(move || {
                            message
                                .clone()
                                .map(|message| message.render(&snapshot.get()))
                                .unwrap_or_default()
                        })
                        .test_id(attention_test)
                        .text_size(px(11.0))
                        .text_color(TEXT)
                    },
                ))
                .child(when(
                    move || has_quarantine,
                    move || {
                        let snapshot = note.locale_snapshot;
                        let message = quarantine_message.clone();
                        text(move || {
                            message
                                .clone()
                                .map(|message| message.render(&snapshot.get()))
                                .unwrap_or_default()
                        })
                        .text_size(px(11.0))
                        .text_color(TEXT)
                    },
                )),
        )
}

pub(crate) fn trash_panel(note: NoteUi) -> impl IntoElement {
    let action = note;
    let snapshot = note.locale_snapshot;
    let title = TrashMessage::plain(MessageId::TrashPanelTitle);
    let close_label = TrashMessage::plain(MessageId::Close);
    let title_text = title.render(&snapshot.get_untracked());
    view()
        .test_id("trash-panel")
        .label(title_text)
        .flex_col()
        .gap(px(6.0))
        .p(px(12.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .items_center()
                .child(
                    text(move || title.render(&snapshot.get()))
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(TEXT),
                )
                .child(
                    button()
                        .test_id("trash-close")
                        .on_press(move || action.trash_open.set(false))
                        .child(
                            text(move || close_label.render(&snapshot.get()))
                                .text_size(px(12.0))
                                .text_color(TEXT),
                        ),
                ),
        )
        .child(when(
            move || note.trash_loading.get(),
            move || {
                let snapshot = note.locale_snapshot;
                text(move || TrashMessage::plain(MessageId::TrashLoading).render(&snapshot.get()))
                    .test_id("trash-loading")
                    .text_size(px(12.0))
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
                .test_id("trash-error")
                .text_size(px(12.0))
                .text_color(TEXT)
            },
        ))
        .child(when(
            move || note.trash_notice.get().is_some(),
            move || {
                let snapshot = note.locale_snapshot;
                text(move || {
                    note.trash_notice
                        .get()
                        .map(|message| message.render(&snapshot.get()))
                        .unwrap_or_default()
                })
                .test_id("trash-notice")
                .text_size(px(12.0))
                .text_color(TEXT)
            },
        ))
        .child(when(
            move || {
                note.trash_entries.get().is_empty()
                    && !note.trash_loading.get()
                    && note.trash_error.get().is_none()
            },
            move || {
                let snapshot = note.locale_snapshot;
                let empty_title = TrashMessage::plain(MessageId::TrashEmptyTitle);
                let empty_description = TrashMessage::plain(MessageId::TrashEmptyDescription);
                view()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        text(move || empty_title.render(&snapshot.get()))
                            .test_id("trash-empty")
                            .text_size(px(13.0))
                            .text_color(TEXT),
                    )
                    .child(
                        text(move || empty_description.render(&snapshot.get()))
                            .text_size(px(12.0))
                            .text_color(TEXT),
                    )
            },
        ))
        .child(
            view()
                .test_id("trash-list")
                .flex_col()
                .gap(px(4.0))
                .child(each(
                    move || {
                        note.trash_entries
                            .get()
                            .into_iter()
                            .filter(|entry| !needs_attention(entry))
                            .collect::<Vec<_>>()
                    },
                    |entry| entry.id.clone(),
                    move |entry, _| entry_row(note, entry.get_untracked()),
                ))
                .child(when(
                    move || note.trash_entries.get().iter().any(needs_attention),
                    move || {
                        view()
                            .test_id("trash-needs-attention")
                            .flex_col()
                            .gap(px(4.0))
                            .child(each(
                                move || {
                                    note.trash_entries
                                        .get()
                                        .into_iter()
                                        .filter(needs_attention)
                                        .collect::<Vec<_>>()
                                },
                                |entry| entry.id.clone(),
                                move |entry, _| entry_row(note, entry.get_untracked()),
                            ))
                    },
                )),
        )
        .child(when(
            move || note.trash_confirm_delete.get().is_some(),
            move || delete_dialog(note),
        ))
}

enum PanelJob {
    List,
    Restore { id: String, name: String },
    Delete { id: String, name: String },
}

enum PanelOutcome {
    Listed(Vec<TrashEntryInfo>),
    Restored { name: String },
    Deleted { name: String },
    Refused(TrashMessage),
}

impl NoteUi {
    fn spawn_panel_job(&self, generation: u64, job: PanelJob) {
        // The root guard is acquired on the engine thread; the blocking worker
        // only uses the opaque port it owns.
        let guard = self.trash_access.get().acquire();
        let lease = Arc::clone(&self.file_lease.get());
        let worker = blocking(move || {
            let Some(_lease) = FileWorkerLeaseForTrash::acquire(lease) else {
                return PanelOutcome::Refused(TrashMessage::plain(MessageId::TrashBusy));
            };
            match job {
                PanelJob::List => match guard.as_deref().map(list_guarded) {
                    Some(TrashOperation::Listed(entries)) => PanelOutcome::Listed(entries),
                    Some(TrashOperation::Refused(message)) => PanelOutcome::Refused(message),
                    Some(_) => {
                        PanelOutcome::Refused(TrashMessage::plain(MessageId::TrashListFailed))
                    }
                    None => PanelOutcome::Refused(TrashMessage::plain(
                        MessageId::TrashRestoreUnavailable,
                    )),
                },
                PanelJob::Restore { id, name } => {
                    match guard
                        .as_deref()
                        .map(|guard| restore_guarded(guard, &id, &name))
                    {
                        Some(TrashOperation::Restored) => PanelOutcome::Restored { name },
                        Some(TrashOperation::Refused(message)) => PanelOutcome::Refused(message),
                        Some(_) => PanelOutcome::Refused(TrashMessage::plain(
                            MessageId::TrashRestoreFailed,
                        )),
                        None => PanelOutcome::Refused(TrashMessage::plain(
                            MessageId::TrashRestoreUnavailable,
                        )),
                    }
                }
                PanelJob::Delete { id, name } => {
                    match guard
                        .as_deref()
                        .map(|guard| permanent_delete_guarded(guard, &id, &name))
                    {
                        Some(TrashOperation::Deleted) => PanelOutcome::Deleted { name },
                        Some(TrashOperation::Refused(message)) => PanelOutcome::Refused(message),
                        Some(_) => PanelOutcome::Refused(TrashMessage::with(
                            MessageId::TrashDeleteFailed,
                            name,
                        )),
                        None => PanelOutcome::Refused(TrashMessage::with(
                            MessageId::TrashDeleteFailed,
                            name,
                        )),
                    }
                }
            }
        });
        let note = *self;
        self.task_owner.run(move || {
            spawn(async move {
                let outcome = worker
                    .await
                    .unwrap_or(PanelOutcome::Refused(TrashMessage::plain(
                        MessageId::TrashListFailed,
                    )));
                note.apply_panel_outcome(generation, outcome);
            });
        });
    }

    fn apply_panel_outcome(&self, generation: u64, outcome: PanelOutcome) {
        if generation != self.trash_panel_generation.get_untracked() {
            return;
        }
        match outcome {
            PanelOutcome::Listed(entries) => {
                self.trash_loading.set(false);
                self.trash_entries.set(entries);
                self.trash_error.set(None);
            }
            PanelOutcome::Restored { name } => {
                self.trash_working.set(false);
                self.trash_notice.set(Some(TrashMessage::with(
                    MessageId::TrashRestoreSuccess,
                    name,
                )));
                self.refresh_trash();
            }
            PanelOutcome::Deleted { name } => {
                self.trash_working.set(false);
                self.trash_confirm_delete.set(None);
                self.trash_delete_name.set(None);
                self.trash_notice.set(Some(TrashMessage::with(
                    MessageId::TrashDeleteSuccess,
                    name,
                )));
                self.refresh_trash();
            }
            PanelOutcome::Refused(message) => {
                self.trash_loading.set(false);
                self.trash_working.set(false);
                self.trash_confirm_delete.set(None);
                self.trash_delete_name.set(None);
                self.trash_error.set(Some(message));
            }
        }
    }

    pub(crate) fn refresh_trash(&self) {
        let generation = self.trash_panel_generation.get_untracked().wrapping_add(1);
        self.trash_panel_generation.set(generation);
        self.trash_loading.set(true);
        self.trash_error.set(None);
        self.spawn_panel_job(generation, PanelJob::List);
    }

    pub(crate) fn perform_trash_restore(&self, id: &str, name: &str) {
        if self.trash_working.get_untracked() || self.trash_loading.get_untracked() {
            return;
        }
        let generation = self.trash_panel_generation.get_untracked().wrapping_add(1);
        self.trash_panel_generation.set(generation);
        self.trash_working.set(true);
        self.trash_error.set(None);
        self.spawn_panel_job(
            generation,
            PanelJob::Restore {
                id: id.to_owned(),
                name: name.to_owned(),
            },
        );
    }

    pub(crate) fn confirm_trash_delete(&self) {
        if self.trash_working.get_untracked() {
            return;
        }
        let Some(id) = self.trash_confirm_delete.get_untracked() else {
            return;
        };
        let name = self.trash_delete_name.get_untracked().unwrap_or_default();
        let generation = self.trash_panel_generation.get_untracked().wrapping_add(1);
        self.trash_panel_generation.set(generation);
        self.trash_working.set(true);
        self.trash_error.set(None);
        self.spawn_panel_job(generation, PanelJob::Delete { id, name });
    }
}
