//! Tests split from note_session_tex_project.rs to keep the module under its line budget.
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::NoteSession;
use crate::note::tex_project::{
    TexProjectBaseline, TexProjectBaselineView, TexProjectMainBinding, TexProjectRow,
};
use crate::note::{NoteError, NoteSeed, TabTitleKind};
use nekooffice_docs::{DocumentId, OpenResult, Refusal, SaveTargetId, WriterFormat};
use nekooffice_platform::tex_project::{TexProjectEntryKind, TexProjectRelativePath};
use nekooffice_platform::{
    CancelFlag, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteRequest,
};
use nekooffice_tex::TexSource;

static NEXT: AtomicU64 = AtomicU64::new(1);

fn baseline() -> TexProjectBaselineView {
    let main_relative = TexProjectRelativePath::new_tex("main.tex").unwrap();
    let rows = vec![
        TexProjectRow::new(
            0,
            "chapters".to_owned(),
            TexProjectEntryKind::Directory,
            false,
            None,
        ),
        TexProjectRow::new(
            1,
            "ch1.tex".to_owned(),
            TexProjectEntryKind::RegularFile,
            false,
            Some(TexProjectRelativePath::new_tex("chapters/ch1.tex").unwrap()),
        ),
        TexProjectRow::new(
            0,
            "main.tex".to_owned(),
            TexProjectEntryKind::RegularFile,
            true,
            Some(main_relative),
        ),
    ];
    TexProjectBaselineView::new(TexProjectBaseline::new(
        rows,
        "main.tex".to_owned(),
        "main.tex".to_owned(),
        false,
        nekooffice_platform::tex_project::TexProjectRootPath::new("/tmp/nko-session-root").unwrap(),
        nekooffice_platform::tex_project::TexProjectRootIdentity::new(1, 2, 3, 0o40700),
    ))
}

fn binding() -> TexProjectMainBinding {
    let base = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/target")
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
            "main.tex".to_owned(),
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
fn member_binding() -> TexProjectMainBinding {
    let base = binding();
    let target = SelectedFileTarget::new_tex("/tmp/nko-tex-project-session/member.tex".to_owned())
        .expect("member target");
    TexProjectMainBinding::new(target, base.baseline().clone())
}

#[test]
fn member_open_keeps_same_arc_title_and_no_disk_alias() {
    let mut session = NoteSession::new(NoteSeed::default());
    let view = baseline();
    let binding = member_binding();
    let target = binding.target().clone();
    let open = session
        .open_tex_project_member(
            view.clone(),
            "member.tex".to_owned(),
            TexSource::from_bytes(b"member body").unwrap(),
            binding,
        )
        .expect("member open");
    let snapshot = session.workspace.snapshot(open).expect("snapshot");
    assert_eq!(snapshot.title, "member.tex");
    assert_eq!(
        snapshot.target,
        Some(SaveTargetId::new("tex-project:1".to_owned()))
    );
    assert!(!snapshot.dirty);
    let tab = &session.tex_tabs[&open];
    assert_eq!(tab.title_kind, TabTitleKind::Literal);
    let project = tab.project.as_ref().expect("project");
    assert!(project.ptr_eq(&view));
    assert_eq!(project.main_display(), "main.tex");
    assert_eq!(project.rows().len(), view.rows().len());
    let main_rows: Vec<_> = project.rows().iter().filter(|row| row.is_main()).collect();
    assert_eq!(main_rows.len(), 1);
    assert_eq!(main_rows[0].name(), "main.tex");
    assert_eq!(
        main_rows[0].relative().map(TexProjectRelativePath::as_str),
        Some("main.tex")
    );
    assert!(project.rows().iter().all(|row| row.name() != "member.tex"));
    let bound = tab.bound_target.as_ref().expect("bound");
    assert_eq!(bound.target.as_os_str(), target.as_os_str());
    assert!(session.disk_paths.is_empty());
    assert!(session.disk_objects.is_empty());
    assert!(session.disk_documents.is_empty());
    assert_eq!(session.next_document_seq, 1);
    let debug = format!("{:?}", session.view().active_tex.expect("active"));
    assert!(!debug.contains("nko-session-root"));
    assert!(!debug.contains("TexProjectRootIdentity {"));
    assert!(!debug.contains("dev: 1"));
    assert!(!debug.contains("ino: 2"));
    assert!(!debug.contains("16896"));
    assert!(debug.contains("TexProjectRootIdentity(..)"));
}

#[test]
fn member_duplicate_target_is_refused_without_identity_advance() {
    let mut session = NoteSession::new(NoteSeed::default());
    let view = baseline();
    let binding = member_binding();
    let target = binding.target().clone();
    let first = session
        .open_tex_project_member(
            view.clone(),
            "member.tex".to_owned(),
            TexSource::from_bytes(b"a").unwrap(),
            binding,
        )
        .expect("first");
    let before_doc = session.next_document_seq;
    let before_display = session.next_display_number;
    let duplicate = TexProjectMainBinding::new(target, member_binding().baseline().clone());
    let error = session
        .open_tex_project_member(
            view,
            "member.tex".to_owned(),
            TexSource::from_bytes(b"b").unwrap(),
            duplicate,
        )
        .expect_err("duplicate");
    assert!(matches!(
        error,
        NoteError::OpenRejected(OpenResult::AlreadyOpen(open)) if open == first
    ));
    assert_eq!(session.next_document_seq, before_doc);
    assert_eq!(session.next_display_number, before_display);
    assert_eq!(session.tex_tabs.len(), 1);
}

#[test]
fn select_bound_target_is_deterministic_active_then_lowest_display() {
    let mut session = NoteSession::new(NoteSeed::default());
    let view = baseline();
    let binding = binding();
    let target = binding.target().clone();
    let first = session
        .open_tex_project(
            view.clone(),
            TexSource::from_bytes(b"a").unwrap(),
            binding.clone(),
        )
        .expect("first");
    let second = session
        .open_tex_project(view, TexSource::from_bytes(b"b").unwrap(), binding)
        .expect("second");
    assert_eq!(
        session.select_bound_tex_open_for_target(&target),
        Some(second)
    );
    session.activate(first).expect("activate first");
    assert_eq!(
        session.select_bound_tex_open_for_target(&target),
        Some(first)
    );
    session
        .show_page(nekooffice_docs::Page::Home)
        .expect("home");
    assert_eq!(
        session.select_bound_tex_open_for_target(&target),
        Some(first)
    );
    let other = SelectedFileTarget::new_tex("/tmp/nko-other.tex".to_owned()).unwrap();
    assert_eq!(session.select_bound_tex_open_for_target(&other), None);
    assert!(session.tex_project_bound_target_matches(first, &target));
    assert!(!session.tex_project_bound_target_matches(first, &other));
}

#[test]
fn member_bind_failure_closes_workspace_tab_atomically() {
    let mut session = NoteSession::new(NoteSeed::default());
    let before_document = session.next_document_seq;
    let before_display = session.next_display_number;
    let error = session
        .open_tex_project_with_binder(
            baseline(),
            "member.tex".to_owned(),
            TexSource::from_bytes(b"x").unwrap(),
            member_binding(),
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

#[test]
fn member_open_sequence_and_display_exhaustion_leave_no_tab_or_identity_advance() {
    let mut session = NoteSession::new(NoteSeed::default());
    session.next_document_seq = u64::MAX;
    let before_display = session.next_display_number;
    let error = session
        .open_tex_project_member(
            baseline(),
            "member.tex".to_owned(),
            TexSource::from_bytes(b"x").unwrap(),
            member_binding(),
        )
        .expect_err("sequence exhausted");
    assert_eq!(error, NoteError::SequenceExhausted);
    assert!(session.workspace.tabs().is_empty());
    assert!(session.tex_tabs.is_empty());
    assert_eq!(session.next_document_seq, u64::MAX);
    assert_eq!(session.next_display_number, before_display);

    let mut session = NoteSession::new(NoteSeed::default());
    session.next_display_number = u64::MAX;
    let before_document = session.next_document_seq;
    let error = session
        .open_tex_project_member(
            baseline(),
            "member.tex".to_owned(),
            TexSource::from_bytes(b"x").unwrap(),
            member_binding(),
        )
        .expect_err("display exhausted");
    assert_eq!(error, NoteError::SequenceExhausted);
    assert!(session.workspace.tabs().is_empty());
    assert!(session.tex_tabs.is_empty());
    assert_eq!(session.next_document_seq, before_document);
    assert_eq!(session.next_display_number, u64::MAX);
}
