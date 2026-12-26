//! Opening a read-only TeX project baseline as a bound TeX tab. The verified
//! main file becomes the tab's save target with its creation baseline; no disk
//! alias, history or settings entry is created and each tab revalidates the
//! main file independently.

use nekooffice_docs::{
    CloseProgress, OpenId, OpenResult, Refusal, SaveTargetId, Workspace, WriterFormat,
};
use nekooffice_tex::TexSource;

use super::note_session::{BoundTarget, NoteSession};
use super::note_session_tex::TexTabState;
use super::tex_project::{TexProjectBaselineView, TexProjectMainBinding};
use super::{NoteError, TabTitleKind};

impl NoteSession {
    pub(crate) fn open_tex_project(
        &mut self,
        baseline: TexProjectBaselineView,
        source: TexSource,
        binding: TexProjectMainBinding,
    ) -> Result<OpenId, NoteError> {
        self.open_tex_project_with_binder(baseline, source, binding, |workspace, open, target| {
            workspace.bind_save_target(open, target)
        })
    }

    fn open_tex_project_with_binder<F>(
        &mut self,
        baseline: TexProjectBaselineView,
        source: TexSource,
        binding: TexProjectMainBinding,
        bind: F,
    ) -> Result<OpenId, NoteError>
    where
        F: FnOnce(&mut Workspace, OpenId, SaveTargetId) -> Result<(), Refusal>,
    {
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
        let target_id = SaveTargetId::new(format!("tex-project:{next_document}"));
        match self
            .workspace
            .open_document(document_id, title, WriterFormat::Tex)
        {
            OpenResult::Opened(open) => {
                if let Err(refusal) = bind(&mut self.workspace, open, target_id.clone()) {
                    // A tab is never left half-bound: close the undecorated
                    // workspace tab before any identity or TeX map is touched.
                    if let CloseProgress::Done(closed) = self.workspace.begin_close(open) {
                        for id in closed {
                            self.tabs.remove(&id);
                            self.tex_tabs.remove(&id);
                        }
                    } else {
                        // A fresh clean tab closes immediately; any other
                        // branch still inserts no tex_tabs entry.
                        debug_assert!(false, "fresh project tab must close before binding");
                    }
                    return Err(NoteError::Refused(refusal));
                }
                let (target, file_baseline) = binding.into_parts();
                self.accept_identity(next_document, next_display);
                self.tex_tabs.insert(
                    open,
                    TexTabState {
                        display: next_display,
                        source,
                        pending: None,
                        generation: 0,
                        title_kind: TabTitleKind::Literal,
                        bound_target: Some(BoundTarget {
                            target_id,
                            target,
                            baseline: Some(file_baseline),
                        }),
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
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::NoteSession;
    use crate::note::tex_project::{
        TexProjectBaseline, TexProjectBaselineView, TexProjectMainBinding,
    };
    use crate::note::{NoteError, NoteSeed};
    use nekooffice_docs::{DocumentId, OpenResult, Refusal, SaveTargetId, WriterFormat};
    use nekooffice_platform::{
        CancelFlag, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
        SelectedFileWriteRequest,
    };
    use nekooffice_tex::TexSource;

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn baseline() -> TexProjectBaselineView {
        TexProjectBaselineView::new(TexProjectBaseline::new(
            Vec::new(),
            "main.tex".to_owned(),
            "main.tex".to_owned(),
            false,
        ))
    }

    fn binding() -> TexProjectMainBinding {
        let base = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../apps/desktop/src-tauri/target")
            })
            .join("nko-tex-project-session");
        fs::create_dir_all(&base).expect("binding dir");
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("binding mode");
        let path = base.join(format!(
            "main-{}-{}.tex",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let target = SelectedFileTarget::new_tex(path.as_os_str().to_os_string()).expect("target");
        let request =
            SelectedFileWriteRequest::new(target.clone(), b"body".to_vec(), 1).expect("request");
        let creation =
            LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
        let file_baseline = creation.created_baseline().cloned().expect("real baseline");
        let _ = fs::remove_file(&path);
        TexProjectMainBinding::new(target, file_baseline)
    }

    #[test]
    fn success_binds_project_main_target_and_baseline() {
        let mut session = NoteSession::new(NoteSeed::default());
        let binding = binding();
        let debug = format!("{binding:?}");
        assert!(debug.contains("target_len"));
        assert!(debug.contains("CreatedFileBaseline("));
        assert!(!debug.contains("nko-tex-project-session"));
        assert!(!debug.contains("main-"));
        let expected_target = binding.target().clone();
        let expected_baseline = binding.baseline().clone();
        let open = session
            .open_tex_project(baseline(), TexSource::from_bytes(b"body").unwrap(), binding)
            .expect("open");
        let snapshot = session.workspace.snapshot(open).expect("snapshot");
        assert_eq!(
            snapshot.target,
            Some(SaveTargetId::new("tex-project:1".to_owned()))
        );
        assert!(!snapshot.dirty);
        let tab = &session.tex_tabs[&open];
        let bound = tab.bound_target.as_ref().expect("bound");
        assert_eq!(
            bound.target_id,
            SaveTargetId::new("tex-project:1".to_owned())
        );
        assert_eq!(bound.target, expected_target);
        assert_eq!(bound.baseline.as_ref(), Some(&expected_baseline));
        assert!(tab.project.is_some());
        assert_eq!(session.next_document_seq, 1);
        assert_eq!(session.next_display_number, 1);
        assert!(session.disk_paths.is_empty());
        assert!(session.disk_objects.is_empty());
        assert!(session.disk_documents.is_empty());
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
            .open_tex_project(baseline(), TexSource::from_bytes(b"x").unwrap(), binding())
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
            .open_tex_project(baseline(), TexSource::from_bytes(b"x").unwrap(), binding())
            .expect_err("input pending");
        assert!(matches!(error, NoteError::InputPending(_)));
    }

    #[test]
    fn bind_failure_closes_workspace_tab_without_advancing_identity() {
        let mut session = NoteSession::new(NoteSeed::default());
        let before_document = session.next_document_seq;
        let before_display = session.next_display_number;
        let error = session
            .open_tex_project_with_binder(
                baseline(),
                TexSource::from_bytes(b"x").unwrap(),
                binding(),
                |_workspace, open, _target| Err(Refusal::SaveTargetMismatch(open)),
            )
            .expect_err("bind failure");
        assert!(matches!(
            error,
            NoteError::Refused(Refusal::SaveTargetMismatch(_))
        ));
        assert!(session.workspace.tabs().is_empty());
        assert!(session.tex_tabs.is_empty());
        assert_eq!(session.next_document_seq, before_document);
        assert_eq!(session.next_display_number, before_display);
    }
}
