//! Opening a picked `.tex` file as an independent memory-only TeX tab.
//! No save target, path alias, baseline or history is created.

use nekooffice_docs::{OpenId, OpenResult, WriterFormat};

use super::note_session::NoteSession;
use super::note_session_tex::TexTabState;
use super::tex_open::OpenedTex;
use super::{NoteError, TabTitleKind};

impl NoteSession {
    pub(crate) fn open_tex_memory(&mut self, opened: OpenedTex) -> Result<OpenId, NoteError> {
        self.can_begin_open()?;
        let (document_id, next_document, next_display) = self.next_identity("tex")?;
        if let Some(existing) = self
            .workspace
            .tabs()
            .into_iter()
            .find(|snapshot| snapshot.doc_id == document_id)
        {
            return Err(NoteError::OpenRejected(OpenResult::AlreadyOpen(
                existing.open,
            )));
        }
        match self
            .workspace
            .open_document(document_id, opened.title, WriterFormat::Tex)
        {
            OpenResult::Opened(open) => {
                self.accept_identity(next_document, next_display);
                self.tex_tabs.insert(
                    open,
                    TexTabState {
                        display: next_display,
                        source: opened.source,
                        pending: None,
                        generation: 0,
                        title_kind: TabTitleKind::Literal,
                        bound_target: None,
                        project: None,
                    },
                );
                Ok(open)
            }
            OpenResult::InputPending(open) => Err(NoteError::InputPending(open)),
            OpenResult::IdentityExhausted => Err(NoteError::SequenceExhausted),
            other => Err(NoteError::OpenRejected(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{NoteSeed, NoteSession};
    use nekooffice_docs::DocumentId;
    use nekooffice_tex::TexSource;

    fn opened(title: &str, bytes: &[u8]) -> OpenedTex {
        OpenedTex {
            title: title.to_owned(),
            source: TexSource::from_bytes(bytes).expect("source"),
        }
    }

    #[test]
    fn success_keeps_exact_bytes_and_starts_clean_without_save_target() {
        let mut session = NoteSession::new(NoteSeed::default());
        let raw = b"\xEF\xBB\xBF\\unknown\r\nX\rY\nZ";
        let open = session
            .open_tex_memory(opened("chapter.tex", raw))
            .expect("open");
        let snapshot = session.workspace.snapshot(open).expect("snapshot");
        assert_eq!(snapshot.title, "chapter.tex");
        assert_eq!(snapshot.revision.get(), 0);
        assert!(!snapshot.dirty);
        assert!(snapshot.target.is_none());
        assert_eq!(session.tex_tabs[&open].source.bytes(), raw);
        assert_eq!(session.tex_tabs[&open].source.view(), "\\unknown\nX\nY\nZ");
        assert_eq!(session.tex_tabs[&open].title_kind, TabTitleKind::Literal);
        assert!(!session.tex_tabs[&open].source.can_undo());
        assert!(!session.tex_tabs[&open].source.can_redo());
        assert!(session.tabs.is_empty());
        assert!(session.disk_paths.is_empty());
    }

    #[test]
    fn edit_and_undo_keep_workspace_dirty_while_resolving_exact_initial_bytes() {
        let mut session = NoteSession::new(NoteSeed::default());
        let raw = b"a\r\nb";
        let open = session.open_tex_memory(opened("a.tex", raw)).expect("open");
        let generation = session.mount_editor(open).expect("mount");
        assert!(matches!(
            session.tex_edit(open, generation, None, "a\nX\nb"),
            Ok(super::super::EditOutcome::Applied { .. })
        ));
        assert!(session.workspace.snapshot(open).expect("snap").dirty);
        assert!(matches!(
            session.tex_undo(open, generation),
            super::super::HistoryOutcome::Applied { .. }
        ));
        let snapshot = session.workspace.snapshot(open).expect("snap");
        assert!(snapshot.dirty);
        assert_eq!(session.tex_tabs[&open].source.bytes(), raw);
        assert_eq!(session.tex_tabs[&open].source.view(), "a\nb");
    }

    #[test]
    fn existing_document_identity_is_rejected_before_open_document() {
        let mut session = NoteSession::new(NoteSeed::default());
        let sentinel = match session.workspace.open_document(
            DocumentId::new("tex-2"),
            "Sentinel",
            WriterFormat::Tex,
        ) {
            OpenResult::Opened(open) => open,
            other => panic!("unexpected sentinel result: {other:?}"),
        };
        session.next_document_seq = 1;
        let before_display = session.next_display_number;
        let error = session
            .open_tex_memory(opened("collision.tex", b"x"))
            .expect_err("identity collision must fail");
        assert!(matches!(error, NoteError::OpenRejected(_)));
        assert_eq!(
            session
                .workspace
                .snapshot(sentinel)
                .expect("sentinel")
                .title,
            "Sentinel"
        );
        assert!(session.tex_tabs.is_empty());
        assert_eq!(session.next_document_seq, 1);
        assert_eq!(session.next_display_number, before_display);
    }

    #[test]
    fn sequence_exhaustion_fails_without_tab_or_sequence_change() {
        let mut session = NoteSession::new(NoteSeed::default());
        session.next_document_seq = u64::MAX;
        assert_eq!(
            session.open_tex_memory(opened("x.tex", b"x")),
            Err(NoteError::SequenceExhausted)
        );
        assert!(session.tex_tabs.is_empty());
        assert_eq!(session.next_document_seq, u64::MAX);
    }
}
