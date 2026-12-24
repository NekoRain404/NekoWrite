use crate::note::note_open::OpenedNote;
use crate::note::note_session_disk::{DiskOpenFailure, DiskOpenOutcome};
use crate::note::{NoteKind, NoteSeed, NoteSession};
use nekooffice_docs::{CloseProgress, SaveTargetId};
use nekooffice_platform::{
    CancelFlag, LinuxSelectedFileReadPort, SelectedFileReadOutcome, SelectedFileReadPort,
    SelectedFileReadRequest, SelectedFileReadSnapshot, SelectedFileTarget,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn opened_note(kind: NoteKind, title: &str, raw_title: &str, source: &str) -> OpenedNote {
    OpenedNote {
        kind,
        title: title.to_owned(),
        raw_title: raw_title.to_owned(),
        source: source.to_owned(),
    }
}

fn fixture_file(name: &str, bytes: &[u8]) -> String {
    let target =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/target");
    let base = std::fs::canonicalize(target)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
        .join("nko-session-disk");
    std::fs::create_dir_all(&base).expect("fixture dir");
    let base = std::fs::canonicalize(base).expect("canonical fixture dir");
    let path = base.join(format!(
        "{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::write(&path, bytes).expect("write fixture");
    path.to_str().expect("utf8 path").to_owned()
}

fn snapshot_of(path: &str) -> SelectedFileReadSnapshot {
    let target = SelectedFileTarget::new(path).expect("target");
    let request = SelectedFileReadRequest::new(target, 1).expect("request");
    match LinuxSelectedFileReadPort::new().read_existing_file(&request, &CancelFlag::new()) {
        SelectedFileReadOutcome::Read(snapshot) => snapshot,
        other => panic!("unexpected read outcome: {other:?}"),
    }
}

#[test]
fn disk_open_binds_baseline_has_exact_facts_and_reopen_gets_new_identity() {
    let path_a = fixture_file("a.md", b"first");
    let path_b = fixture_file("b.md", b"first");
    let _ = std::fs::remove_file(&path_b);
    std::fs::hard_link(&path_a, &path_b).expect("hardlink");
    let snap_a = snapshot_of(&path_a);
    let snap_b = snapshot_of(&path_b);
    assert_eq!(snap_a.object(), snap_b.object());
    let target_a = SelectedFileTarget::new(&path_a).expect("target a");
    let target_b = SelectedFileTarget::new(&path_b).expect("target b");
    let mut session = NoteSession::new(NoteSeed::default());
    let target_a1 = SaveTargetId::new("open-file:1");
    let opened = session
        .open_disk_file(
            opened_note(NoteKind::Md, "a.md", "a.md", "first"),
            target_a.clone(),
            target_a1.clone(),
            snap_a.clone(),
        )
        .expect("opened");
    assert_eq!(opened, DiskOpenOutcome::Opened);
    let open = session.workspace.active_document().expect("active");
    let snap = session.workspace.snapshot(open).expect("snapshot");
    assert_eq!(snap.title, "a.md");
    assert_eq!(snap.format, NoteKind::Md.document_format());
    assert_eq!(snap.revision, nekooffice_docs::Revision::default());
    assert_eq!(snap.saved_revision, nekooffice_docs::Revision::default());
    assert!(!snap.dirty);
    assert_eq!(snap.owner.get(), 1);
    assert_eq!(snap.target, Some(target_a1.clone()));
    let tab = &session.tabs[&open];
    assert!(!tab.opened_copy);
    assert!(tab.opened_disk);
    assert_eq!(tab.raw_title, "a.md");
    assert_eq!(tab.source.assembled(), "first");
    let bound = tab.bound_target.as_ref().expect("bound");
    assert_eq!(bound.target_id, target_a1);
    assert_eq!(bound.target, target_a);
    assert_eq!(bound.baseline.as_ref(), Some(snap_a.baseline()));
    let view = session.view();
    let doc = view.active_doc.expect("active doc");
    assert!(doc.opened_disk);
    assert!(!doc.opened_copy);
    assert!(doc.target_bound);
    assert!(doc.baseline_available);
    assert_eq!(
        session.disk_paths.get(std::ffi::OsStr::new(&path_a)),
        Some(&open)
    );
    assert_eq!(session.disk_objects.get(snap_a.object()), Some(&open));

    // Dirty state survives path and object alias hits without overwrite.
    let generation = session.mount_editor(open).expect("mount");
    session
        .edit_from_editor(open, generation, None, "edited")
        .expect("edit");
    let target_a2 = SelectedFileTarget::new(&path_a).expect("target a2");
    assert_eq!(
        session
            .open_disk_file(
                opened_note(NoteKind::Md, "other.md", "other.md", "first"),
                target_a2,
                SaveTargetId::new("open-file:2"),
                snap_a.clone(),
            )
            .expect("same path"),
        DiskOpenOutcome::Activated
    );
    assert_eq!(
        session
            .open_disk_file(
                opened_note(NoteKind::Md, "b.md", "b.md", "first"),
                target_b.clone(),
                SaveTargetId::new("open-file:3"),
                snap_b.clone(),
            )
            .expect("alias"),
        DiskOpenOutcome::Activated
    );
    let snap_after = session.workspace.snapshot(open).expect("snapshot");
    assert_eq!(snap_after.title, "a.md");
    assert_eq!(snap_after.target, Some(SaveTargetId::new("open-file:1")));
    assert!(snap_after.dirty);
    assert_eq!(session.tabs[&open].source.assembled(), "edited");
    assert_eq!(
        session.tabs[&open]
            .bound_target
            .as_ref()
            .expect("bound")
            .baseline
            .as_ref(),
        Some(snap_a.baseline())
    );
    assert_eq!(session.tabs.len(), 1);
    assert_eq!(
        session.disk_paths.get(std::ffi::OsStr::new(&path_b)),
        Some(&open)
    );
    let old_doc_id = snap.doc_id.clone();
    assert_eq!(
        session.disk_documents.get(std::ffi::OsStr::new(&path_a)),
        Some(&old_doc_id)
    );
    assert_eq!(
        session.disk_documents.get(std::ffi::OsStr::new(&path_b)),
        Some(&old_doc_id)
    );

    // Closing the tab drops every active alias but preserves per-path
    // document identities; reopening an alias gets a fresh OpenId/owner1
    // and a fresh target binding.
    match session.begin_close_tab(open).expect("close") {
        CloseProgress::Prompt(_) => {
            let token = session.view().prompt.expect("prompt").token;
            assert!(matches!(
                session
                    .answer_prompt(token, nekooffice_docs::CloseDecision::Discard)
                    .expect("discard"),
                CloseProgress::Done(_)
            ));
        }
        other => panic!("unexpected close progress: {other:?}"),
    }
    assert!(session.disk_paths.is_empty());
    assert!(session.disk_objects.is_empty());
    assert_eq!(
        session.disk_documents.get(std::ffi::OsStr::new(&path_a)),
        Some(&old_doc_id)
    );
    assert_eq!(
        session.disk_documents.get(std::ffi::OsStr::new(&path_b)),
        Some(&old_doc_id)
    );
    let target_b3 = SelectedFileTarget::new(&path_b).expect("target b3");
    assert_eq!(
        session
            .open_disk_file(
                opened_note(NoteKind::Md, "b.md", "b.md", "first"),
                target_b3,
                SaveTargetId::new("open-file:4"),
                snap_b,
            )
            .expect("reopen"),
        DiskOpenOutcome::Opened
    );
    let new_open = session.workspace.active_document().expect("new active");
    assert_ne!(new_open, open);
    let new_snap = session.workspace.snapshot(new_open).expect("new snapshot");
    assert_eq!(new_snap.doc_id, old_doc_id);
    assert_eq!(new_snap.owner.get(), 1);
    assert_eq!(new_snap.target, Some(SaveTargetId::new("open-file:4")));
    assert!(!new_snap.dirty);
    assert_eq!(session.tabs[&new_open].display, 2);
    assert!(!session.tabs[&new_open].opened_copy);
    assert!(session.tabs[&new_open].opened_disk);
    assert_eq!(
        session.disk_paths.get(std::ffi::OsStr::new(&path_b)),
        Some(&new_open)
    );
    assert_eq!(session.disk_objects.get(snap_a.object()), Some(&new_open));
}

#[test]
fn defensive_activated_and_format_conflict_do_not_rewrite_or_map() {
    let path = fixture_file("defensive.md", b"body");
    let target = SelectedFileTarget::new(&path).expect("target");
    let snapshot = snapshot_of(&path);

    let mut session = NoteSession::new(NoteSeed::default());
    let existing = session.new_note(NoteKind::Md).expect("existing");
    let before = session.workspace.snapshot(existing).expect("before");
    session.next_document_seq = 0; // force disk candidate to collide on note-1
    assert_eq!(
        session
            .open_disk_file(
                opened_note(NoteKind::Md, "different.md", "different.md", "body"),
                target.clone(),
                SaveTargetId::new("open-file:1"),
                snapshot.clone(),
            )
            .expect("defensive activates"),
        DiskOpenOutcome::Activated
    );
    let after = session.workspace.snapshot(existing).expect("after");
    assert_eq!(after.title, before.title);
    assert_eq!(after.target, before.target);
    assert_eq!(after.revision, before.revision);
    assert_eq!(after.owner, before.owner);
    assert!(session.disk_paths.is_empty());
    assert!(session.disk_objects.is_empty());
    assert!(session.disk_documents.is_empty());
    assert_eq!(session.tabs.len(), 1);
    assert!(!session.tabs[&existing].opened_disk);
    assert!(session.tabs[&existing].bound_target.is_none());

    let mut conflict = NoteSession::new(NoteSeed::default());
    let existing = conflict.new_note(NoteKind::Mdx).expect("existing");
    let before = conflict.workspace.snapshot(existing).expect("before");
    conflict.next_document_seq = 0;
    assert_eq!(
        conflict.open_disk_file(
            opened_note(NoteKind::Md, "different.md", "different.md", "body"),
            target.clone(),
            SaveTargetId::new("open-file:1"),
            snapshot.clone(),
        ),
        Err(DiskOpenFailure::FormatConflict)
    );
    let after = conflict.workspace.snapshot(existing).expect("after");
    assert_eq!(after.title, before.title);
    assert_eq!(after.format, before.format);
    assert_eq!(after.target, before.target);
    assert!(conflict.disk_paths.is_empty());
    assert!(conflict.disk_objects.is_empty());
    assert!(conflict.disk_documents.is_empty());
    assert_eq!(conflict.tabs.len(), 1);
    assert!(!conflict.tabs[&existing].opened_disk);

    // Object alias format conflict writes no path/document mapping and
    // leaves the original tab untouched.
    let alias_path = fixture_file("alias.mdx", b"body");
    let _ = std::fs::remove_file(&alias_path);
    std::fs::hard_link(&path, &alias_path).expect("hardlink");
    let alias = SelectedFileTarget::new(alias_path.clone()).expect("alias target");
    let mut session = NoteSession::new(NoteSeed::default());
    session
        .open_disk_file(
            opened_note(NoteKind::Md, "defensive.md", "defensive.md", "body"),
            target,
            SaveTargetId::new("open-file:1"),
            snapshot.clone(),
        )
        .expect("opened");
    let open = session.workspace.active_document().expect("active");
    let generation = session.mount_editor(open).expect("mount");
    session
        .edit_from_editor(open, generation, None, "kept")
        .expect("edit");
    assert_eq!(
        session.open_disk_file(
            opened_note(NoteKind::Mdx, "alias.mdx", "alias.mdx", "body"),
            alias,
            SaveTargetId::new("open-file:2"),
            snapshot,
        ),
        Err(DiskOpenFailure::FormatConflict)
    );
    assert_eq!(session.disk_paths.len(), 1);
    assert!(
        !session
            .disk_paths
            .contains_key(std::ffi::OsStr::new(&alias_path))
    );
    assert_eq!(session.disk_documents.len(), 1);
    assert!(
        !session
            .disk_documents
            .contains_key(std::ffi::OsStr::new(&alias_path))
    );
    let snap = session.workspace.snapshot(open).expect("snapshot");
    assert_eq!(snap.title, "defensive.md");
    assert_eq!(snap.target, Some(SaveTargetId::new("open-file:1")));
    assert_eq!(session.tabs[&open].source.assembled(), "kept");
    assert_eq!(session.tabs.len(), 1);
}

#[test]
fn window_close_clears_every_disk_mapping() {
    let path = fixture_file("window.md", b"body");
    let target = SelectedFileTarget::new(&path).expect("target");
    let snapshot = snapshot_of(&path);
    let mut session = NoteSession::new(NoteSeed::default());
    session
        .open_disk_file(
            opened_note(NoteKind::Md, "window.md", "window.md", "body"),
            target,
            SaveTargetId::new("open-file:1"),
            snapshot,
        )
        .expect("opened");
    assert_eq!(session.disk_paths.len(), 1);
    assert_eq!(session.disk_objects.len(), 1);
    assert_eq!(session.disk_documents.len(), 1);
    assert!(matches!(
        session.begin_close_window().expect("close window"),
        CloseProgress::Done(_)
    ));
    assert!(session.disk_paths.is_empty());
    assert!(session.disk_objects.is_empty());
    assert!(session.disk_documents.is_empty());
}

#[test]
fn clean_disk_tab_close_clears_active_aliases_and_reopen_gets_fresh_binding() {
    let path = fixture_file("clean.md", b"body");
    let target = SelectedFileTarget::new(path.clone()).expect("target");
    let snapshot = snapshot_of(&path);
    let mut session = NoteSession::new(NoteSeed::default());
    session
        .open_disk_file(
            opened_note(NoteKind::Md, "clean.md", "clean.md", "body"),
            target.clone(),
            SaveTargetId::new("open-file:1"),
            snapshot.clone(),
        )
        .expect("opened");
    let open = session.workspace.active_document().expect("active");
    match session.begin_close_tab(open).expect("close clean") {
        CloseProgress::Done(closed) => assert_eq!(closed, vec![open]),
        other => panic!("unexpected clean close progress: {other:?}"),
    }
    assert!(session.disk_paths.is_empty());
    assert!(session.disk_objects.is_empty());
    assert_eq!(session.disk_documents.len(), 1);
    assert!(session.tabs.is_empty());
    assert_eq!(
        session
            .open_disk_file(
                opened_note(NoteKind::Md, "clean.md", "clean.md", "body"),
                target,
                SaveTargetId::new("open-file:2"),
                snapshot,
            )
            .expect("reopen"),
        DiskOpenOutcome::Opened
    );
    let reopened = session.workspace.active_document().expect("active");
    assert_ne!(reopened, open);
    let snap = session.workspace.snapshot(reopened).expect("snapshot");
    assert_eq!(snap.owner.get(), 1);
    assert_eq!(snap.target, Some(SaveTargetId::new("open-file:2")));
    assert_eq!(session.disk_documents.len(), 1);
}
