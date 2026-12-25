//! Reactive note UI handle bundle and shared construction.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use nekooffice_docs::{ActiveView, OpenId, Page, SaveTicket};
use nekooffice_platform::existing_file_replace::ExistingFileReplacePort;
use nekooffice_platform::save_history::HistoryVersionSummary;
use nekooffice_platform::{
    CancelFlag, ExistingFileCheckPort, SelectedFilePort, SelectedFileReadPort,
};
use nsh_core::prelude::*;

use super::command_palette::PaletteFocusSource;
use super::note_commands::NoteCommandId;
use super::note_save_history_policy::{
    HistoryDocumentGates, HistoryLoadPhase, HistorySelection, HistorySourceBinding,
};
use super::*;
use crate::route::{HOME_ROUTE_ID, TEMPLATES_ROUTE_ID};
use crate::snapshot::LocaleSnapshot;
use crate::startup_migration::root_session::HistoryAccess;
use crate::startup_migration::root_session::TrashAccess;
use crate::trash::copy::TrashMessage;
use nekooffice_platform::trash::TrashEntryInfo;

#[derive(Clone, Copy)]
pub(crate) struct NoteUi {
    pub(crate) session: Stored<NoteSession>,
    pub(crate) view: Signal<NoteView>,
    pub(crate) editor_text: Signal<String>,
    pub(crate) editor_reset: Signal<u64>,
    pub(crate) edit_error: Signal<bool>,
    pub(crate) history_error: Signal<Option<String>>,
    pub(crate) new_failed: Signal<bool>,
    pub(crate) close_blocked: Signal<Option<String>>,
    pub(crate) close_stale: Signal<bool>,
    pub(crate) status: Signal<Option<String>>,
    pub(crate) current_route: Signal<&'static str>,
    pub(crate) close_requests: Signal<u64>,
    pub(crate) open_pending: Signal<bool>,
    pub(crate) open_ticket: Signal<u64>,
    pub(crate) open_kind: Signal<Option<open_disk::OpenKind>>,
    pub(crate) open_phase: Signal<open_disk::OpenPhase>,
    pub(crate) disk_open_cancel: Stored<Option<CancelFlag>>,
    pub(crate) open_status: Signal<Option<String>>,
    pub(crate) open_error: Signal<Option<String>>,
    pub(crate) panel_open: Signal<bool>,
    pub(crate) task_owner: Owner,
    pub(crate) selected_file: Stored<Arc<dyn SelectedFilePort>>,
    pub(crate) existing_file: Stored<Arc<dyn ExistingFileCheckPort>>,
    pub(crate) existing_file_replace: Stored<Arc<dyn ExistingFileReplacePort>>,
    pub(crate) selected_file_read: Stored<Arc<dyn SelectedFileReadPort>>,
    pub(crate) save_copy_phase: Signal<save_copy::SaveCopyPhase>,
    pub(crate) save_copy_status: Signal<Option<String>>,
    pub(crate) save_copy_error: Signal<Option<String>>,
    pub(crate) save_copy_prompt_status: Signal<Option<String>>,
    pub(crate) save_copy_prompt_error: Signal<Option<String>>,
    pub(crate) save_copy_context: Stored<Option<CopyContext>>,
    pub(crate) save_copy_ticket: Signal<Option<u64>>,
    pub(crate) file_lease: Stored<Arc<AtomicBool>>,
    pub(crate) file_lease_epoch: Signal<u64>,
    pub(crate) save_copy_cancel: Stored<Option<CancelFlag>>,
    pub(crate) save_phase: Signal<SavePhase>,
    pub(crate) save_status: Signal<Option<String>>,
    pub(crate) save_error: Signal<Option<String>>,
    pub(crate) save_history_warning: Signal<Option<String>>,
    pub(crate) history_open: Signal<bool>,
    pub(crate) history_phase: Signal<HistoryLoadPhase>,
    pub(crate) history_versions: Signal<Vec<HistoryVersionSummary>>,
    pub(crate) history_selected: Signal<Option<HistorySelection>>,
    pub(crate) history_confirm: Signal<bool>,
    pub(crate) save_history_load_error: Signal<Option<String>>,
    pub(crate) save_history_status: Signal<Option<String>>,
    pub(crate) history_restore_error: Signal<Option<String>>,
    pub(crate) history_restore_pending: Signal<bool>,
    pub(crate) history_binding: Stored<Option<HistorySourceBinding>>,
    pub(crate) history_cancel: Stored<Option<CancelFlag>>,
    pub(crate) history_gates: Stored<Arc<HistoryDocumentGates>>,
    pub(crate) save_history_button_ref: ElementRef,
    pub(crate) history_primary_ref: ElementRef,
    pub(crate) history_close_ref: ElementRef,
    pub(crate) save_context: Stored<Option<SaveContext>>,
    pub(crate) save_ticket: Signal<Option<u64>>,
    pub(crate) save_docs_ticket: Stored<Option<SaveTicket>>,
    pub(crate) save_cancel: Stored<Option<CancelFlag>>,
    pub(crate) bound_save_context: Stored<Option<BoundSaveContext>>,
    pub(crate) history_access: Stored<Arc<dyn HistoryAccess>>,
    pub(crate) trash_access: Stored<Arc<dyn TrashAccess>>,
    pub(crate) trash_open: Signal<bool>,
    pub(crate) trash_entries: Signal<Vec<TrashEntryInfo>>,
    pub(crate) trash_loading: Signal<bool>,
    pub(crate) trash_error: Signal<Option<TrashMessage>>,
    pub(crate) trash_notice: Signal<Option<TrashMessage>>,
    pub(crate) trash_move_status: Signal<Option<TrashMessage>>,
    pub(crate) trash_working: Signal<bool>,
    pub(crate) trash_confirm_delete: Signal<Option<String>>,
    pub(crate) trash_delete_name: Signal<Option<String>>,
    pub(crate) trash_confirm_move: Signal<Option<crate::note::TrashTarget>>,
    pub(crate) trash_dirty: Signal<Option<crate::note::TrashTarget>>,
    pub(crate) trash_after_save: Signal<Option<crate::note::TrashTarget>>,
    pub(crate) trash_button_ref: ElementRef,
    pub(crate) trash_reservations: Signal<Vec<crate::note::TrashReservation>>,
    pub(crate) trash_generation: Signal<u64>,
    pub(crate) trash_panel_generation: Signal<u64>,
    pub(crate) locale_snapshot: Signal<LocaleSnapshot>,
    pub(crate) rename_open: Signal<Option<OpenId>>,
    pub(crate) rename_generation: Signal<u64>,
    pub(crate) rename_text: Signal<String>,
    pub(crate) rename_composing: Signal<bool>,
    pub(crate) rename_error: Signal<Option<String>>,
    pub(crate) search_open: Signal<bool>,
    pub(crate) search_query: Signal<String>,
    pub(crate) search_composing: Signal<bool>,
    pub(crate) search_results: Signal<SearchResults>,
    pub(crate) search_selected: Signal<Option<usize>>,
    pub(crate) palette_open: Signal<bool>,
    pub(crate) palette_query: Signal<String>,
    pub(crate) palette_composing: Signal<bool>,
    pub(crate) palette_selected: Signal<Option<NoteCommandId>>,
    pub(crate) palette_notice: Signal<Option<&'static str>>,
    pub(crate) palette_generation: Signal<u64>,
    pub(crate) palette_executing: Signal<bool>,
    pub(crate) palette_execute_generation: Stored<u64>,
    pub(crate) palette_after_save_generation: Stored<Option<u64>>,
    pub(crate) palette_return_source: Stored<PaletteFocusSource>,
    pub(crate) tab_refs: Stored<HashMap<OpenId, ElementRef>>,
    pub(crate) editor_ref: ElementRef,
    pub(crate) palette_input_ref: ElementRef,
    pub(crate) palette_row_refs: [ElementRef; NoteCommandId::COUNT],
    pub(crate) search_input_ref: ElementRef,
    pub(crate) search_row_refs: [ElementRef; MAX_SEARCH_RESULTS],
    pub(crate) home_new_md_ref: ElementRef,
    pub(crate) templates_route_ref: ElementRef,
}

fn route_for_active(active: ActiveView) -> &'static str {
    match active {
        ActiveView::Page(Page::Templates) => TEMPLATES_ROUTE_ID,
        ActiveView::Page(Page::Home) | ActiveView::Document(_) => HOME_ROUTE_ID,
    }
}

/// Higher-layer owners that consume Escape before Settings or a close prompt.
/// Deliberately excludes Home, the prompt itself and focus policy: those stay
/// with each caller so the shared list has one meaning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EscapeOwners {
    pub(crate) search_open: bool,
    pub(crate) search_composing: bool,
    pub(crate) palette_open: bool,
    pub(crate) palette_composing: bool,
    pub(crate) rename_open: bool,
    pub(crate) rename_composing: bool,
    pub(crate) any_tab_input_pending: bool,
    pub(crate) save_pending: bool,
    pub(crate) save_copy_pending: bool,
    pub(crate) open_pending: bool,
    pub(crate) history_open: bool,
    pub(crate) history_restore_pending: bool,
    pub(crate) trash_confirm_move: bool,
    pub(crate) trash_confirm_delete: bool,
    pub(crate) trash_dirty: bool,
    pub(crate) trash_reservation_active: bool,
    pub(crate) trash_panel_busy: bool,
}

pub(crate) fn escape_higher_owner_active(owners: EscapeOwners) -> bool {
    owners.search_open
        || owners.search_composing
        || owners.palette_open
        || owners.palette_composing
        || owners.rename_open
        || owners.rename_composing
        || owners.any_tab_input_pending
        || owners.save_pending
        || owners.save_copy_pending
        || owners.open_pending
        || owners.history_open
        || owners.history_restore_pending
        || owners.trash_confirm_move
        || owners.trash_confirm_delete
        || owners.trash_dirty
        || owners.trash_reservation_active
        || owners.trash_panel_busy
}

impl NoteUi {
    pub(crate) fn new(
        seed: NoteSeed,
        reject_next_edit: bool,
        open_ticket_seed: u64,
        panel_open: Signal<bool>,
        ports: NoteFilePorts,
        status: Signal<Option<String>>,
        current_route: Signal<&'static str>,
    ) -> Self {
        let session = stored(if reject_next_edit {
            NoteSession::new(seed).with_edit_refusal_once()
        } else {
            NoteSession::new(seed)
        });
        let view = signal(session.with(|session| session.view()));
        let initial_body = view
            .get_untracked()
            .active_doc
            .map(|doc| doc.body)
            .unwrap_or_default();
        let note = Self {
            session,
            view,
            editor_text: signal_with(initial_body, SignalEquals::Never),
            editor_reset: signal(0u64),
            edit_error: signal(false),
            history_error: signal(None::<String>),
            new_failed: signal(false),
            close_blocked: signal(None::<String>),
            close_stale: signal(false),
            status,
            current_route,
            close_requests: signal(0u64),
            open_pending: signal(false),
            open_ticket: signal(open_ticket_seed),
            open_kind: signal(None::<open_disk::OpenKind>),
            open_phase: signal(open_disk::OpenPhase::Idle),
            disk_open_cancel: stored(None::<CancelFlag>),
            open_status: signal(None::<String>),
            open_error: signal(None::<String>),
            panel_open,
            task_owner: Owner::current(),
            selected_file: stored(ports.selected),
            existing_file: stored(ports.existing),
            existing_file_replace: stored(ports.existing_replace),
            selected_file_read: stored(ports.read),
            save_copy_phase: signal(save_copy::SaveCopyPhase::Idle),
            save_copy_status: signal(None::<String>),
            save_copy_error: signal(None::<String>),
            save_copy_prompt_status: signal(None::<String>),
            save_copy_prompt_error: signal(None::<String>),
            save_copy_context: stored(None::<CopyContext>),
            save_copy_ticket: signal(None::<u64>),
            file_lease: stored(Arc::new(AtomicBool::new(false))),
            file_lease_epoch: signal(0u64),
            save_copy_cancel: stored(None::<CancelFlag>),
            save_phase: signal(SavePhase::Idle),
            save_status: signal(None::<String>),
            save_error: signal(None::<String>),
            save_history_warning: signal(None::<String>),
            history_open: signal(false),
            history_phase: signal(HistoryLoadPhase::Idle),
            history_versions: signal(Vec::new()),
            history_selected: signal(None::<HistorySelection>),
            history_confirm: signal(false),
            save_history_load_error: signal(None::<String>),
            save_history_status: signal(None::<String>),
            history_restore_error: signal(None::<String>),
            history_restore_pending: signal(false),
            history_binding: stored(None::<HistorySourceBinding>),
            history_cancel: stored(None::<CancelFlag>),
            history_gates: stored(Arc::new(HistoryDocumentGates::default())),
            save_history_button_ref: element_ref(),
            history_primary_ref: element_ref(),
            history_close_ref: element_ref(),
            save_context: stored(None::<SaveContext>),
            save_ticket: signal(None::<u64>),
            save_docs_ticket: stored(None::<SaveTicket>),
            save_cancel: stored(None::<CancelFlag>),
            bound_save_context: stored(None::<BoundSaveContext>),
            history_access: stored(ports.history),
            trash_access: stored(ports.trash),
            trash_open: signal(false),
            trash_entries: signal(Vec::new()),
            trash_loading: signal(false),
            trash_error: signal(None),
            trash_notice: signal(None),
            trash_move_status: signal(None),
            trash_working: signal(false),
            trash_confirm_delete: signal(None),
            trash_delete_name: signal(None),
            trash_confirm_move: signal(None),
            trash_dirty: signal(None),
            trash_after_save: signal(None),
            trash_button_ref: element_ref(),
            trash_reservations: signal(Vec::new()),
            trash_generation: signal(0u64),
            trash_panel_generation: signal(0u64),
            locale_snapshot: signal(LocaleSnapshot::bootstrap()),
            rename_open: signal(None::<OpenId>),
            rename_generation: signal(0u64),
            rename_text: signal_with(String::new(), SignalEquals::Never),
            rename_composing: signal(false),
            rename_error: signal(None::<String>),
            search_open: signal(false),
            search_query: signal(String::new()),
            search_composing: signal(false),
            search_results: signal(SearchResults::default()),
            search_selected: signal(None::<usize>),
            palette_open: signal(false),
            palette_query: signal(String::new()),
            palette_composing: signal(false),
            palette_selected: signal(None::<NoteCommandId>),
            palette_notice: signal(None::<&'static str>),
            palette_generation: signal(0u64),
            palette_executing: signal(false),
            palette_execute_generation: stored(0u64),
            palette_after_save_generation: stored(None),
            palette_return_source: stored(PaletteFocusSource::Document),
            tab_refs: stored(HashMap::new()),
            editor_ref: element_ref(),
            palette_input_ref: element_ref(),
            palette_row_refs: std::array::from_fn(|_| element_ref()),
            search_input_ref: element_ref(),
            search_row_refs: std::array::from_fn(|_| element_ref()),
            home_new_md_ref: element_ref(),
            templates_route_ref: element_ref(),
        };
        note.sync();
        note
    }

    pub(crate) fn with_locale_snapshot(mut self, snapshot: Signal<LocaleSnapshot>) -> Self {
        self.locale_snapshot = snapshot;
        self
    }

    pub(crate) fn trash_text(&self, message: &TrashMessage) -> String {
        message.render(&self.locale_snapshot.get_untracked())
    }

    pub(crate) fn set_trash_busy_status(&self) {
        self.status.set(Some(self.trash_text(&TrashMessage::plain(
            nekooffice_localization::MessageId::TrashBusy,
        ))));
    }

    pub(crate) fn sync(&self) {
        let (view, route) = self
            .session
            .with(|session| (session.view(), route_for_active(session.active())));
        let body = view
            .active_doc
            .as_ref()
            .map(|doc| doc.body.clone())
            .unwrap_or_default();
        self.view.set(view);
        self.current_route.set(route);
        self.editor_text.set(body);
        self.history_error.set(None);
    }

    pub(crate) fn restore_editor_text(&self) {
        let body = self
            .view
            .get_untracked()
            .active_doc
            .map(|doc| doc.body)
            .unwrap_or_default();
        self.editor_text.set(body);
        self.editor_reset
            .update(|reset| *reset = reset.wrapping_add(1));
    }

    pub(crate) fn prompt_live(&self) -> bool {
        self.view.get().prompt.is_some()
    }

    pub(crate) fn prompt_live_untracked(&self) -> bool {
        self.view.get_untracked().prompt.is_some()
    }

    /// Guards both Settings Escape dismissal and the deferred focus return:
    /// Home, no prompt and no higher owner keep the key available.
    pub(crate) fn settings_escape_ready(&self) -> bool {
        let view = self.view.get_untracked();
        view.active == ActiveView::Page(Page::Home)
            && view.prompt.is_none()
            && !self.escape_higher_owner_active()
    }

    /// Snapshot every Escape owner without subscribing the key callback; the
    /// shared predicate below is also the single source for Settings and the
    /// close prompt so the two lists cannot drift.
    pub(crate) fn escape_owners(&self) -> EscapeOwners {
        let view = self.view.get_untracked();
        EscapeOwners {
            search_open: self.search_open.get_untracked(),
            search_composing: self.search_composing.get_untracked(),
            palette_open: self.palette_open.get_untracked(),
            palette_composing: self.palette_composing.get_untracked(),
            rename_open: self.rename_open.get_untracked().is_some(),
            rename_composing: self.rename_composing.get_untracked(),
            // Any open tab may own IME input, including a background or
            // window-round target while Home has no active document.
            any_tab_input_pending: view.tabs.iter().any(|tab| tab.input_pending)
                || view
                    .active_doc
                    .as_ref()
                    .is_some_and(|doc| doc.input_pending),
            save_pending: self.save_pending_untracked(),
            save_copy_pending: self.save_copy_pending_untracked(),
            open_pending: self.open_pending.get_untracked(),
            history_open: self.history_open.get_untracked(),
            history_restore_pending: self.history_restore_pending.get_untracked(),
            trash_confirm_move: self.trash_confirm_move.get_untracked().is_some(),
            trash_confirm_delete: self.trash_confirm_delete.get_untracked().is_some(),
            trash_dirty: self.trash_dirty.get_untracked().is_some(),
            trash_reservation_active: self.trash_reservation_active(),
            trash_panel_busy: self.trash_panel_busy_untracked(),
        }
    }

    pub(crate) fn escape_higher_owner_active(&self) -> bool {
        escape_higher_owner_active(self.escape_owners())
    }

    pub(crate) fn is_page(&self, page: Page) -> bool {
        self.view.get().active == ActiveView::Page(page)
    }

    pub(crate) fn has_active_document(&self) -> bool {
        self.view.get().active_doc.is_some()
    }
}
