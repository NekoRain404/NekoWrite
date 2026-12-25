//! Opening a read-only TeX project baseline as an ordinary memory-only TeX
//! tab. No save target, path alias, baseline or history is created.

use nekooffice_docs::{OpenId, OpenResult, WriterFormat};
use nekooffice_tex::TexSource;

use super::note_session::NoteSession;
use super::note_session_tex::TexTabState;
use super::tex_project::TexProjectBaselineView;
use super::{NoteError, TabTitleKind};

impl NoteSession {
    pub(crate) fn open_tex_project(
        &mut self,
        baseline: TexProjectBaselineView,
        source: TexSource,
    ) -> Result<OpenId, NoteError> {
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
        let title = baseline.title().to_owned();
        match self
            .workspace
            .open_document(document_id, title, WriterFormat::Tex)
        {
            OpenResult::Opened(open) => {
                self.accept_identity(next_document, next_display);
                self.tex_tabs.insert(
                    open,
                    TexTabState {
                        display: next_display,
                        source,
                        pending: None,
                        generation: 0,
                        title_kind: TabTitleKind::Literal,
                        bound_target: None,
                        project: Some(baseline),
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
    use super::NoteSession;
    use crate::note::tex_project::{TexProjectBaseline, TexProjectBaselineView};
    use crate::note::{NoteError, NoteSeed};
    use nekooffice_docs::{DocumentId, OpenResult, WriterFormat};
    use nekooffice_tex::TexSource;

    fn baseline() -> TexProjectBaselineView {
        TexProjectBaselineView::new(TexProjectBaseline::new(
            Vec::new(),
            "main.tex".to_owned(),
            "main.tex".to_owned(),
            false,
        ))
    }

    #[test]
    fn already_open_input_pending_and_prompt_are_refused_without_identity_change() {
        let mut session = NoteSession::new(NoteSeed::default());
        let sentinel = match session.workspace.open_document(
            DocumentId::new("tex-1"),
            "Sentinel",
            WriterFormat::Tex,
        ) {
            OpenResult::Opened(open) => open,
            other => panic!("sentinel: {other:?}"),
        };
        session.next_document_seq = 0;
        let before = session.next_display_number;
        let error = session
            .open_tex_project(baseline(), TexSource::from_bytes(b"x").unwrap())
            .expect_err("already open");
        assert!(matches!(
            error,
            NoteError::OpenRejected(OpenResult::AlreadyOpen(_))
        ));
        assert_eq!(session.next_display_number, before);
        let _ = sentinel;

        let mut session = NoteSession::new(NoteSeed::default());
        let open = session.new_tex().expect("tex");
        let generation = session.mount_editor(open).expect("mount");
        let _ = session
            .tex_composition_started(open, generation)
            .expect("composition");
        let error = session
            .open_tex_project(baseline(), TexSource::from_bytes(b"x").unwrap())
            .expect_err("input pending");
        assert!(matches!(error, NoteError::InputPending(_)));
    }
}
