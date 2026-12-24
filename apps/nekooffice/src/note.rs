//! NKO-101/103 in-memory Markdown source session UI and shared handle.
//!
//! `NoteSession` owns the pure transitions; this module holds the reactive
//! handle bundle, exact copy/selectors and the shared Home/Templates additions.
//! No filesystem, renderer, vault or save path is connected here.

mod note_close_prompt;
mod note_editor;
mod note_file_lease;
mod note_history;
mod note_open;
mod note_rename;
mod note_save;
mod note_session;
mod note_session_copy;
mod note_session_history;
mod note_session_save;
mod note_session_title;
mod note_tabs;
mod note_window;
mod open_flow;
mod save_copy;
mod save_copy_prompt;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use nekooffice_docs::{ActiveView, OpenId, OpenResult, Page, Refusal, Revision, SaveTicket};
use nekooffice_platform::{CancelFlag, SelectedFilePort};
use nsh_core::prelude::*;

use crate::route::{HOME_ROUTE_ID, TEMPLATES_ROUTE_ID};

pub(crate) use note_history::{action_button, action_button_disabled};
pub(crate) use note_save::{
    CLOSE_SAVE_BOUND_REASON, CLOSE_SAVE_PENDING, CLOSE_SAVE_RECONCILING,
    CLOSE_SAVE_TARGETLESS_REASON, SaveContext, SavePhase, save_controls,
};
pub use note_session::NoteSession;
pub use note_session_copy::CapturedCopy;
pub(crate) use note_session_copy::CopyContext;
pub use note_session_history::HistoryOutcome;
pub use note_session_save::CapturedSave;
pub use note_session_title::{MAX_NOTE_TITLE_BYTES, NoteTitleError};

pub(crate) use crate::startup_migration::{BORDER, MUTED, PANEL, TEXT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    Md,
    Mdx,
}

impl NoteKind {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Md => "Untitled MD",
            Self::Mdx => "Untitled MDX",
        }
    }

    pub const fn format(self) -> nekooffice_docs::WriterFormat {
        match self {
            Self::Md => nekooffice_docs::WriterFormat::Md,
            Self::Mdx => nekooffice_docs::WriterFormat::Mdx,
        }
    }

    pub(crate) fn document_format(self) -> nekooffice_docs::DocumentFormat {
        nekooffice_docs::DocumentFormat::Writer(self.format())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoteSeed {
    pub documents: u64,
    pub displays: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabView {
    pub open: OpenId,
    pub display: u64,
    pub title: String,
    pub dirty: bool,
    pub input_pending: bool,
    pub revision: Revision,
    pub target_bound: bool,
    pub reconciling: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveNoteView {
    pub open: OpenId,
    pub display: u64,
    pub title: String,
    pub body: String,
    pub assembled: String,
    pub dirty: bool,
    pub input_pending: bool,
    pub revision: Revision,
    pub opened_copy: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub target_bound: bool,
    pub reconciling: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptView {
    pub token: nekooffice_docs::PromptToken,
    pub target: OpenId,
    pub display: u64,
    pub title: String,
    pub window: bool,
    pub target_bound: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteView {
    pub active: ActiveView,
    pub tabs: Vec<TabView>,
    pub active_doc: Option<ActiveNoteView>,
    pub prompt: Option<PromptView>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteError {
    PromptActive,
    InputPending(OpenId),
    StaleEditor,
    PromptBlocksEdit,
    StaleInput(OpenId),
    StaleAnswer,
    Refused(Refusal),
    SequenceExhausted,
    OpenRejected(OpenResult),
    NoActiveDocument,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditOutcome {
    Applied {
        revision: Revision,
        committed_input: bool,
    },
    Unchanged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompositionOutcome {
    Started(nekooffice_docs::InputToken),
    AlreadyPending,
    Cancelled,
    Unchanged,
}

pub(crate) const NEW_MD_LABEL: &str = "New Markdown (.md)";
pub(crate) const NEW_MDX_LABEL: &str = "New Markdown (.mdx)";
pub(crate) const EDITOR_LABEL: &str = "Markdown source";
pub(crate) const EDITOR_PLACEHOLDER: &str = "Type Markdown source…";
pub(crate) const CLEAN_STATUS: &str = "No unsaved changes (memory only; not saved)";
pub(crate) const DIRTY_STATUS: &str = "Unsaved changes — memory only, not saved";
pub(crate) const CLEAN_BOUND_STATUS: &str = "No unsaved changes (saved to file).";
pub(crate) const DIRTY_BOUND_STATUS: &str = "Unsaved changes — not saved to file.";
pub(crate) const RECONCILING_STATUS: &str =
    "Save result unconfirmed — saving and closing are blocked.";
pub(crate) const COMPOSING_STATUS: &str = "Composition pending (preedit is not document text)";
pub(crate) const SAVE_LABEL: &str = "Save (disabled)";
pub(crate) const SAVE_AVAILABLE_LABEL: &str = "Save…";
pub(crate) const MEMORY_SOURCE_TITLE: &str = "Memory source (not saved)";
pub(crate) const DOCUMENT_SOURCE_TITLE: &str = "Document source";
pub(crate) const EDIT_ERROR: &str =
    "Edit rejected; the source was restored to the last accepted memory text.";
pub(crate) const NEW_FAILED: &str =
    "Could not open a new memory tab: the in-memory document sequence is exhausted.";
pub(crate) const IME_PENDING: &str =
    "Finish (Enter) or cancel (Esc) the input method composition first.";
pub(crate) const CLOSE_CANCELLED: &str = "Close cancelled — changes kept in memory.";
pub(crate) const TAB_CLOSED: &str = "Tab closed.";
pub(crate) const BLOCKED_CHANGED: &str =
    "Close cannot complete: the document changed while the prompt was open. Nothing was discarded.";
pub(crate) const BLOCKED_WINDOW_RECHECK: &str =
    "Close cannot complete: the window changed while the prompt was open. Nothing was discarded.";
pub(crate) const CLOSE_STALE: &str =
    "That close prompt is no longer current; the current prompt stays open.";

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
    pub(crate) open_status: Signal<Option<String>>,
    pub(crate) open_error: Signal<Option<String>>,
    pub(crate) panel_open: Signal<bool>,
    pub(crate) task_owner: Owner,
    pub(crate) selected_file: Stored<Arc<dyn SelectedFilePort>>,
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
    pub(crate) save_context: Stored<Option<SaveContext>>,
    pub(crate) save_ticket: Signal<Option<u64>>,
    pub(crate) save_docs_ticket: Stored<Option<SaveTicket>>,
    pub(crate) save_cancel: Stored<Option<CancelFlag>>,
    pub(crate) rename_open: Signal<Option<OpenId>>,
    pub(crate) rename_generation: Signal<u64>,
    pub(crate) rename_text: Signal<String>,
    pub(crate) rename_composing: Signal<bool>,
    pub(crate) rename_error: Signal<Option<String>>,
}

fn route_for_active(active: ActiveView) -> &'static str {
    match active {
        ActiveView::Page(Page::Templates) => TEMPLATES_ROUTE_ID,
        ActiveView::Page(Page::Home) | ActiveView::Document(_) => HOME_ROUTE_ID,
    }
}

impl NoteUi {
    pub(crate) fn new(
        seed: NoteSeed,
        reject_next_edit: bool,
        open_ticket_seed: u64,
        panel_open: Signal<bool>,
        selected_file: Arc<dyn SelectedFilePort>,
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
            open_status: signal(None::<String>),
            open_error: signal(None::<String>),
            panel_open,
            task_owner: Owner::current(),
            selected_file: stored(selected_file),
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
            save_context: stored(None::<SaveContext>),
            save_ticket: signal(None::<u64>),
            save_docs_ticket: stored(None::<SaveTicket>),
            save_cancel: stored(None::<CancelFlag>),
            rename_open: signal(None::<OpenId>),
            rename_generation: signal(0u64),
            rename_text: signal_with(String::new(), SignalEquals::Never),
            rename_composing: signal(false),
            rename_error: signal(None::<String>),
        };
        note.sync();
        note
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

    pub(crate) fn is_page(&self, page: Page) -> bool {
        self.view.get().active == ActiveView::Page(page)
    }

    pub(crate) fn has_active_document(&self) -> bool {
        self.view.get().active_doc.is_some()
    }
}

pub(crate) fn close_feedback(note: NoteUi) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(4.0))
        .child(when(
            move || note.close_stale.get(),
            move || {
                view().child(
                    text(CLOSE_STALE)
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-close-stale"),
                )
            },
        ))
        .child(when(
            move || note.close_blocked.get().is_some(),
            move || {
                view().child(
                    text(move || note.close_blocked.get().unwrap_or_default())
                        .text_size(px(12.0))
                        .text_color(TEXT)
                        .test_id("note-close-blocked"),
                )
            },
        ))
}

pub(crate) use note_close_prompt::close_prompt_panel;
pub(crate) use note_editor::document_panel;
pub(crate) use note_tabs::{content_area, tab_strip};
pub(crate) use note_window::bind_window;
pub(crate) use open_flow::{home_section, templates_notice};

#[cfg(test)]
mod tests {
    use super::NoteUi;

    #[test]
    fn note_ui_handle_stays_copy() {
        fn assert_copy<T: Copy>() {}
        assert_copy::<NoteUi>();
    }
}
