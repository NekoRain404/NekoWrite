//! Tab title creation and in-memory display-title rename.
//!
//! `raw_title` is the per-tab editing fact source kept only in memory; docs
//! `Workspace` owns the escaped display title. Rename never touches body,
//! revision, dirty state, opened-copy origin or any file.

use std::ffi::OsStr;

use nekooffice_docs::{DocumentId, OpenId, OpenResult, Workspace};
use nekooffice_migration::escape_inventory_display;
use nekooffice_note::{NoteSource, TextHistory};

use super::note_session::{NoteSession, NoteTabState};
use super::{NoteError, NoteKind, TabTitleKind};

pub const MAX_NOTE_TITLE_BYTES: usize = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteTitleError {
    PromptActive,
    NoSuchTab,
    Empty,
    TooLong,
    InputPending,
}

fn apply_renamed_display(
    workspace: &mut Workspace,
    doc_id: &DocumentId,
    display: String,
) -> Result<(), NoteTitleError> {
    if workspace.rename_document(doc_id, display) {
        Ok(())
    } else {
        Err(NoteTitleError::NoSuchTab)
    }
}

impl NoteSession {
    pub fn new_note(&mut self, kind: NoteKind) -> Result<OpenId, NoteError> {
        let title = kind.title().to_owned();
        let raw_title = title.clone();
        self.create_note(kind, title, raw_title, None, false, kind.title_kind())
    }

    /// Legacy three-argument open: the passed title is used verbatim as both
    /// display and raw title; it is never re-escaped here.
    pub fn open_source(
        &mut self,
        kind: NoteKind,
        title: impl Into<String>,
        source: &str,
    ) -> Result<OpenId, NoteError> {
        let title = title.into();
        let raw_title = title.clone();
        self.create_note(
            kind,
            title,
            raw_title,
            Some(source),
            true,
            TabTitleKind::Literal,
        )
    }

    /// Open with an already-escaped display title and a separate raw basename
    /// used to prefill later rename editing.
    pub fn open_source_with_raw(
        &mut self,
        kind: NoteKind,
        display_title: String,
        raw_title: String,
        source: &str,
    ) -> Result<OpenId, NoteError> {
        self.create_note(
            kind,
            display_title,
            raw_title,
            Some(source),
            true,
            TabTitleKind::Literal,
        )
    }

    fn create_note(
        &mut self,
        kind: NoteKind,
        title: String,
        raw_title: String,
        source: Option<&str>,
        opened_copy: bool,
        title_kind: TabTitleKind,
    ) -> Result<OpenId, NoteError> {
        self.can_begin_open()?;
        let (document_id, next_document, next_display) = self.next_identity("note")?;
        match self
            .workspace
            .new_document(document_id, title, kind.document_format())
        {
            OpenResult::Opened(open) => {
                self.accept_identity(next_document, next_display);
                let source = match source {
                    Some(source) => NoteSource::from_source(source),
                    None => NoteSource::blank(),
                };
                self.tabs.insert(
                    open,
                    NoteTabState {
                        display: next_display,
                        source,
                        pending: None,
                        generation: 0,
                        title_kind,
                        opened_copy,
                        opened_disk: false,
                        raw_title,
                        history: TextHistory::default(),
                        bound_target: None,
                    },
                );
                Ok(open)
            }
            OpenResult::InputPending(open) => Err(NoteError::InputPending(open)),
            OpenResult::IdentityExhausted => Err(NoteError::SequenceExhausted),
            other => Err(NoteError::OpenRejected(other)),
        }
    }

    /// Raw title for the active tab, used to prefill rename editing.
    pub fn active_raw_title(&self) -> Option<String> {
        let open = self.workspace.active_document()?;
        self.tabs.get(&open).map(|tab| tab.raw_title.clone())
    }

    pub fn rename(&mut self, open: OpenId, raw_title: String) -> Result<(), NoteTitleError> {
        if self.prompt.is_some() {
            return Err(NoteTitleError::PromptActive);
        }
        let Some(snapshot) = self.workspace.snapshot(open) else {
            return Err(NoteTitleError::NoSuchTab);
        };
        if !self.tabs.contains_key(&open) {
            return Err(NoteTitleError::NoSuchTab);
        }
        if raw_title.trim().is_empty() {
            return Err(NoteTitleError::Empty);
        }
        if raw_title.len() > MAX_NOTE_TITLE_BYTES {
            return Err(NoteTitleError::TooLong);
        }
        if snapshot.input_pending {
            return Err(NoteTitleError::InputPending);
        }
        let display = escape_inventory_display(OsStr::new(&raw_title));
        apply_renamed_display(&mut self.workspace, &snapshot.doc_id, display)?;
        if let Some(tab) = self.tabs.get_mut(&open) {
            tab.raw_title = raw_title;
            tab.title_kind = TabTitleKind::Literal;
        }
        Ok(())
    }

    pub(crate) fn tab_input_pending(&self, open: OpenId) -> Option<bool> {
        self.tabs.contains_key(&open).then(|| {
            self.workspace
                .snapshot(open)
                .is_some_and(|snapshot| snapshot.input_pending)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{CompositionOutcome, NoteSeed, PromptView, TabKind, TabTitleKind};
    use nekooffice_docs::{CloseDecision, CloseProgress};

    fn dirty_md(session: &mut NoteSession) -> OpenId {
        let open = session.new_note(NoteKind::Md).expect("md");
        let generation = session.mount_editor(open).expect("mount");
        session
            .edit_from_editor(open, generation, None, "dirty")
            .expect("edit");
        open
    }

    #[test]
    fn rename_background_tab_escapes_once_and_keeps_identity_and_body() {
        let mut session = NoteSession::new(NoteSeed::default());
        let first = session.new_note(NoteKind::Md).expect("md");
        let generation = session.mount_editor(first).expect("mount");
        session
            .edit_from_editor(first, generation, None, "body")
            .expect("edit");
        let second = session.new_note(NoteKind::Mdx).expect("mdx");
        let before = session.workspace.snapshot(first).expect("snapshot");
        let display_number = session.tabs[&first].display;
        let raw = "  A\\bad\u{0001}\u{202E}  ";
        let expected = escape_inventory_display(OsStr::new(raw));
        assert_eq!(expected, "  A\\\\bad\\x01\\u{202E}  ");
        assert_eq!(session.rename(first, raw.to_owned()), Ok(()));
        let after = session.workspace.snapshot(first).expect("snapshot");
        assert_eq!(after.doc_id, before.doc_id);
        assert_eq!(after.open, before.open);
        assert_eq!(after.title, expected);
        assert_eq!(after.revision, before.revision);
        assert_eq!(after.dirty, before.dirty);
        assert_eq!(after.target, before.target);
        assert_eq!(after.format, before.format);
        assert_eq!(session.tabs[&first].display, display_number);
        assert_eq!(session.tabs[&first].source.assembled(), "body");
        assert!(!session.tabs[&first].opened_copy);
        assert_eq!(session.active_raw_title().as_deref(), Some("Untitled MDX"));
        assert_eq!(session.rename(second, "same".to_owned()), Ok(()));
        assert_eq!(session.rename(first, "same".to_owned()), Ok(()));
        let titles: Vec<_> = session
            .view()
            .tabs
            .iter()
            .map(|tab| (tab.open, tab.title.clone()))
            .collect();
        assert_eq!(
            titles,
            vec![(first, "same".to_owned()), (second, "same".to_owned())]
        );
        session.activate(first).expect("activate");
        assert_eq!(session.active_raw_title().as_deref(), Some("same"));
    }

    #[test]
    fn rename_validates_in_frozen_order_without_changing_titles() {
        let mut session = NoteSession::new(NoteSeed::default());
        let open = dirty_md(&mut session);
        let original_title = session.view().tabs[0].title.clone();
        let original_raw = session.active_raw_title();
        assert_eq!(
            session.rename(open, "".to_owned()),
            Err(NoteTitleError::Empty)
        );
        assert_eq!(
            session.rename(open, " \t\n ".to_owned()),
            Err(NoteTitleError::Empty)
        );
        assert_eq!(
            session.rename(open, "a".repeat(256)),
            Err(NoteTitleError::TooLong)
        );
        assert_eq!(
            session.rename(open, "汉".repeat(86)),
            Err(NoteTitleError::TooLong)
        );
        assert_eq!(session.view().tabs[0].title, original_title);
        assert_eq!(session.active_raw_title(), original_raw);
        assert_eq!(session.tabs[&open].title_kind, TabTitleKind::NoteUntitledMd);
        assert_eq!(session.rename(open, "a".repeat(255)), Ok(()));
        assert_eq!(session.rename(open, "汉".repeat(85)), Ok(()));
        assert_eq!(session.view().tabs[0].title, "汉".repeat(85));
        let clean = session.new_note(NoteKind::Md).expect("clean");
        let _ = session.begin_close_tab(clean).expect("close clean");
        assert_eq!(
            session.rename(clean, "x".to_owned()),
            Err(NoteTitleError::NoSuchTab)
        );
        assert_eq!(session.view().tabs.len(), 1);
        assert_eq!(session.tabs[&open].raw_title, "汉".repeat(85));
    }

    #[test]
    fn prompt_and_target_ime_pending_errors_do_not_confuse_active_tab() {
        let mut session = NoteSession::new(NoteSeed::default());
        let first = session.new_note(NoteKind::Md).expect("first");
        let second = session.new_note(NoteKind::Mdx).expect("second");
        session.activate(first).expect("activate first");
        let generation = session.mount_editor(first).expect("mount");
        assert!(matches!(
            session.composition_started(first, generation),
            Ok(CompositionOutcome::Started(_))
        ));
        assert_eq!(
            session.rename(first, "renamed".to_owned()),
            Err(NoteTitleError::InputPending)
        );
        assert_eq!(
            session.rename(first, "".to_owned()),
            Err(NoteTitleError::Empty)
        );
        assert_eq!(
            session.rename(first, "a".repeat(256)),
            Err(NoteTitleError::TooLong)
        );
        assert_eq!(session.rename(second, "renamed".to_owned()), Ok(()));
        assert_eq!(session.view().tabs[1].title, "renamed");
        let pending = session.pending_token(first);
        assert!(matches!(
            session.composition_ended(first, generation, pending),
            Ok(CompositionOutcome::Cancelled)
        ));

        let dirty = dirty_md(&mut session);
        session.activate(dirty).expect("activate dirty");
        assert_eq!(
            session.title_kind_for(dirty),
            Some(TabTitleKind::NoteUntitledMd)
        );
        let prompt = match session.begin_close_tab(dirty).expect("prompt") {
            CloseProgress::Prompt(prompt) => prompt,
            other => panic!("unexpected progress: {other:?}"),
        };
        assert!(
            matches!(session.prompt.as_ref(), Some(state) if state.prompt.token == prompt.token)
        );
        assert_eq!(
            session.rename(dirty, "blocked".to_owned()),
            Err(NoteTitleError::PromptActive)
        );
        assert_eq!(
            session.view().prompt.as_ref(),
            Some(&PromptView {
                token: prompt.token,
                target: dirty,
                display: session.tabs[&dirty].display,
                kind: TabKind::Note,
                title_kind: TabTitleKind::NoteUntitledMd,
                title: "Untitled MD".to_owned(),
                window: false,
                target_bound: false,
            })
        );
        assert!(matches!(
            session.answer_prompt(prompt.token, CloseDecision::Cancel),
            Ok(CloseProgress::Cancelled(_))
        ));
        assert_eq!(session.rename(dirty, "after".to_owned()), Ok(()));
    }

    #[test]
    fn rename_document_false_maps_to_no_such_tab_without_change() {
        let mut workspace = Workspace::new();
        assert_eq!(
            apply_renamed_display(&mut workspace, &DocumentId::new("missing"), "x".to_owned()),
            Err(NoteTitleError::NoSuchTab)
        );
        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_note(NoteKind::Md).expect("md");
        assert_eq!(session.tabs[&open].raw_title, "Untitled MD");
    }

    #[test]
    fn legacy_open_source_and_with_raw_keep_exact_display_and_raw() {
        let mut session = NoteSession::new(NoteSeed::default());
        let legacy = session
            .open_source(NoteKind::Mdx, "A\\u{202E}.mdx", "body")
            .expect("legacy");
        assert_eq!(session.view().tabs[0].title, "A\\u{202E}.mdx");
        assert_eq!(session.view().tabs[0].title_kind, TabTitleKind::Literal);
        assert_eq!(
            session.active_raw_title().as_deref(),
            Some("A\\u{202E}.mdx")
        );
        let raw = "bad\u{0001}\\name.md";
        let display = escape_inventory_display(OsStr::new(raw));
        let opened = session
            .open_source_with_raw(NoteKind::Md, display.clone(), raw.to_owned(), "source")
            .expect("with raw");
        assert_eq!(session.view().active_doc.as_ref().unwrap().title, display);
        assert_eq!(
            session.view().active_doc.as_ref().unwrap().title_kind,
            TabTitleKind::Literal
        );
        assert_eq!(session.active_raw_title().as_deref(), Some(raw));
        assert!(session.view().active_doc.as_ref().unwrap().opened_copy);
        assert_eq!(session.rename(opened, raw.to_owned()), Ok(()));
        assert_eq!(session.view().active_doc.as_ref().unwrap().title, display);
        assert_eq!(session.rename(legacy, raw.to_owned()), Ok(()));
        assert_eq!(session.view().tabs[0].title, display);
        assert_eq!(session.view().tabs[0].title.matches("\\\\u").count(), 0);
        assert_eq!(session.rename(opened, "new\u{202E}".to_owned()), Ok(()));
        assert_eq!(
            session.view().active_doc.as_ref().unwrap().title,
            "new\\u{202E}"
        );
        assert!(session.view().active_doc.unwrap().opened_copy);
    }
    #[test]
    fn disk_open_keeps_literal_title_kind() {
        use crate::note::note_open::OpenedNote;
        use crate::note::note_session_disk::DiskOpenOutcome;
        use nekooffice_docs::SaveTargetId;
        use nekooffice_platform::{
            CancelFlag, LinuxSelectedFileReadPort, SelectedFileReadOutcome, SelectedFileReadPort,
            SelectedFileReadRequest, SelectedFileTarget,
        };
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src-tauri/target");
        let dir = std::fs::canonicalize(dir).expect("target dir");
        let path = dir.join("nko-title-disk.md");
        std::fs::write(&path, b"disk").expect("write fixture");
        let target = SelectedFileTarget::new(path.to_str().expect("path")).expect("target");
        let request = SelectedFileReadRequest::new(target.clone(), 1).expect("request");
        let snapshot = match LinuxSelectedFileReadPort::new()
            .read_existing_file(&request, &CancelFlag::new())
        {
            SelectedFileReadOutcome::Read(snapshot) => snapshot,
            other => panic!("unexpected read: {other:?}"),
        };
        let mut session = NoteSession::new(NoteSeed::default());
        let opened = OpenedNote {
            kind: NoteKind::Md,
            title: "d.md".into(),
            raw_title: "d.md".into(),
            source: "d".into(),
        };
        assert_eq!(
            session.open_disk_file(opened, target, SaveTargetId::new("d:1"), snapshot),
            Ok(DiskOpenOutcome::Opened)
        );
        let open = session.workspace.active_document().expect("active");
        assert_eq!(session.title_kind_for(open), Some(TabTitleKind::Literal));
        assert_eq!(
            session.view().active_doc.unwrap().title_kind,
            TabTitleKind::Literal
        );
    }
}
