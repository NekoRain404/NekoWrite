//! NKO-101/103 in-memory Markdown source session UI and shared handle.
//!
//! `NoteSession` owns the pure transitions; this module holds the reactive
//! handle bundle, exact copy/selectors and the shared Home/Templates additions.
//! No filesystem, renderer, vault or save path is connected here.

mod command_palette;
#[cfg(test)]
mod note_actions_missing_tests;
mod note_close_prompt;
mod note_close_prompt_tex;
mod note_close_prompt_view;
mod note_commands;
mod note_constants;
mod note_editor;
mod note_escape;
mod note_feedback;
mod note_file_lease;
mod note_history;
#[cfg(test)]
mod note_home_missing_tests;
mod note_new_shortcut;
mod note_open;
mod note_ports;
mod note_rename;
mod note_save;
mod note_save_history;
#[cfg(test)]
mod note_save_history_boundary_tests;
#[cfg(test)]
mod note_save_history_missing_tests;
mod note_save_history_policy;
#[cfg(test)]
mod note_save_history_tests;
mod note_save_history_view;
#[cfg(test)]
mod note_save_missing_tests;
mod note_search;
mod note_session;
mod note_session_copy;
mod note_session_cycle;
mod note_session_disk;
mod note_session_editor;
mod note_session_history;
mod note_session_identity;
mod note_session_replace;
mod note_session_restore_copy;
mod note_session_restore_feedback;
mod note_session_restore_worker;
mod note_session_save;
mod note_session_search;
mod note_session_tex;
mod note_session_tex_bound_save;
mod note_session_tex_copy;
mod note_session_tex_open;
mod note_session_tex_project;
mod note_session_tex_save;
mod note_session_title;
mod note_session_view;
mod note_tab_cycle;
mod note_tabs;
mod note_tabs_chip;
mod note_tabs_tex;
mod note_trash;
mod note_ui;
mod note_ui_sync;
mod note_window;
mod open_disk;
mod open_flow;
mod open_flow_view;
mod save_copy;
mod save_copy_prompt;
mod save_copy_view;
mod tex_bound_save;
mod tex_bound_save_flow;
mod tex_copy;
mod tex_copy_flow;
mod tex_copy_view;
mod tex_editor;
mod tex_home;
mod tex_open;
mod tex_open_flow;
mod tex_open_home;
mod tex_outline;
mod tex_outline_view;
mod tex_project;
mod tex_project_flow;
mod tex_project_member_flow;
mod tex_project_view;
mod tex_save;
mod tex_save_flow;
mod tex_save_view;
mod writer_copy;
mod writer_copy_flow;
mod writer_copy_view;
mod writer_open;
mod writer_open_flow;
mod writer_open_home;
mod writer_preview_view;
mod writer_session;

use nekooffice_docs::{ActiveView, OpenId, OpenResult, Refusal, Revision};
use nekooffice_localization::{Message, MessageId};
use nsh_core::prelude::*;

use crate::selector::text_for;

pub(crate) use command_palette::command_palette;
pub(crate) use note_commands::NoteCommandId;
pub(crate) use note_constants::*;
pub(crate) use note_escape::{EscapeOwners, escape_higher_owner_active};
pub(crate) use note_feedback::{CloseBlocked, close_blocked_reason};
pub(crate) use note_file_lease::FileWorkerLeaseForTrash;
pub(crate) use note_history::action_button;
pub(crate) use note_ports::NoteFilePorts;
pub(crate) use note_save::{BoundSaveContext, SaveContext, SavePhase, save_controls};
pub(crate) use note_save_history_view::{save_history_panel, save_history_warning};
pub(crate) use note_search::search_overlay;
pub use note_search::{
    MAX_SEARCH_QUERY_SCALARS, MAX_SEARCH_RESULTS, MAX_SNIPPET_SCALARS, SearchHit, SearchPosition,
    SearchResults, SearchTab, search_tabs,
};
pub use note_session::NoteSession;
pub use note_session_copy::CapturedCopy;
pub(crate) use note_session_copy::CopyContext;
pub use note_session_history::HistoryOutcome;
pub use note_session_save::CapturedSave;
#[cfg(test)]
pub(crate) use note_session_save::FirstSaveStart;
pub use note_session_title::{MAX_NOTE_TITLE_BYTES, NoteTitleError};
pub(crate) use note_trash::{TrashReservation, TrashTarget, note_trash_button, trash_dialogs};
pub(crate) use note_ui::NoteUi;
#[cfg(test)]
pub(crate) use save_copy::SaveCopyPhase;

pub(crate) use crate::startup_migration::{BORDER, MUTED, PANEL, TEXT};
pub(crate) use tex_project_flow::bind_confirm_guard as bind_tex_project_guard;
pub(crate) use tex_project_view::confirm_panel as tex_project_confirm_panel;
pub(crate) use tex_save::TexSaveContext;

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

    pub(crate) const fn title_kind(self) -> TabTitleKind {
        match self {
            Self::Md => TabTitleKind::NoteUntitledMd,
            Self::Mdx => TabTitleKind::NoteUntitledMdx,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Note,
    Tex,
    Writer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabTitleKind {
    Literal,
    TexUntitled,
    NoteUntitledMd,
    NoteUntitledMdx,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabView {
    pub open: OpenId,
    pub display: u64,
    pub kind: TabKind,
    pub title_kind: TabTitleKind,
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
    pub title_kind: TabTitleKind,
    pub body: String,
    pub assembled: String,
    pub dirty: bool,
    pub input_pending: bool,
    pub revision: Revision,
    pub opened_copy: bool,
    pub opened_disk: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub target_bound: bool,
    pub reconciling: bool,
    pub baseline_available: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveTexView {
    pub open: OpenId,
    pub display: u64,
    pub text: String,
    pub revision: Revision,
    pub dirty: bool,
    pub input_pending: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub target_bound: bool,
    pub reconciling: bool,
    pub baseline_available: bool,
    pub(crate) project: Option<tex_project::TexProjectBaselineView>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ActiveWriterView {
    pub open: OpenId,
    pub display: u64,
    pub title: String,
    pub format: nekooffice_writer::DocFileFormat,
    pub preview: String,
    pub truncated: bool,
    pub source_bytes_len: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptView {
    pub token: nekooffice_docs::PromptToken,
    pub target: OpenId,
    pub display: u64,
    pub kind: TabKind,
    pub title_kind: TabTitleKind,
    pub title: String,
    pub window: bool,
    pub target_bound: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteView {
    pub active: ActiveView,
    pub tabs: Vec<TabView>,
    pub active_doc: Option<ActiveNoteView>,
    pub active_tex: Option<ActiveTexView>,
    pub active_writer: Option<ActiveWriterView>,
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
    EditRefused(OpenId),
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

pub(crate) fn close_feedback(note: NoteUi) -> impl IntoElement {
    let snapshot = note.locale_snapshot;
    view()
        .flex_col()
        .gap(px(4.0))
        .child(when(
            move || note.close_stale.get(),
            move || {
                view().child(
                    text(move || {
                        text_for(&snapshot.get(), Message::new(MessageId::NoteCloseStale))
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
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
                    text(move || {
                        note.close_blocked
                            .get()
                            .map(|blocked| {
                                text_for(&snapshot.get(), Message::new(blocked.message()))
                            })
                            .unwrap_or_default()
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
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
#[cfg(test)]
pub(crate) use note_window::bind_window;
pub(crate) use note_window::bind_window_with_settings;
pub(crate) use open_flow_view::{home_section, templates_notice};

#[cfg(test)]
mod tests {
    use super::NoteUi;
    #[test]
    fn note_ui_handle_stays_copy() {
        fn assert_copy<T: Copy>() {}
        assert_copy::<NoteUi>();
    }
}
