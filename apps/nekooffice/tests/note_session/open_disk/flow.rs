use super::*;
use nekooffice_platform::ExistingFileCheckOutcome as Outcome;
use nsh_core::file_dialog::{FileRequest, OpenDialogKind};

fn assert_home_ready(app: &Headless) -> Result<(), String> {
    assert!(present(app, "id:note-home-open-disk-file")?);
    assert!(present(app, "id:note-home-open-file")?);
    for selector in [
        "id:note-home-new-md",
        "id:note-home-new-mdx",
        "id:note-home-open-disk-file",
        "id:note-home-open-file",
    ] {
        assert!(
            app.screen().enabled(selector)?,
            "{selector} enabled on Home"
        );
    }
    assert!(!present(app, "id:note-open-pending")?);
    assert!(!present(app, "id:note-open-reading")?);
    Ok(())
}

#[test]
fn home_disk_action_two_rows_notice_and_pick_shape_are_exact() -> Result<(), String> {
    let parts = start_disk_app(Vec::new(), Vec::new(), Vec::new(), None, None)?;
    let mut app = parts.app;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:note-home-notice"), HOME_NOTICE);
    assert_eq!(view_text(&app, "id:note-home-open-disk-file"), DISK_LABEL);
    assert_eq!(view_text(&app, "id:note-home-open-file"), MEMORY_LABEL);
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-home-open-disk-file"))?
            .expect("disk button node")
            .name,
        DISK_LABEL
    );
    for selector in [
        "id:note-home-new-md",
        "id:note-home-new-mdx",
        "id:note-home-open-disk-file",
        "id:note-home-open-file",
    ] {
        assert_visible_layout(&app, selector)?;
    }
    let md = app
        .screen()
        .layout("id:note-home-new-md")?
        .expect("md layout");
    let mdx = app
        .screen()
        .layout("id:note-home-new-mdx")?
        .expect("mdx layout");
    let disk = app
        .screen()
        .layout("id:note-home-open-disk-file")?
        .expect("disk layout");
    let memory = app
        .screen()
        .layout("id:note-home-open-file")?
        .expect("memory layout");
    assert!((md.bounds.origin.y.0 - mdx.bounds.origin.y.0).abs() < 1.0);
    assert!((disk.bounds.origin.y.0 - memory.bounds.origin.y.0).abs() < 1.0);
    assert!(disk.bounds.origin.y.0 > md.bounds.origin.y.0);
    assert!(disk.bounds.origin.x.0 < memory.bounds.origin.x.0);

    choose_paths(&mut app, Vec::new())?;
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-status", CANCELLED)?;
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-reading")?);
    assert_home_ready(&app)?;
    let requests = app.screen().file_requests();
    assert_eq!(requests.len(), 1);
    match &requests[0] {
        FileRequest::OpenDialog(dialog) => {
            assert_eq!(dialog.kind, OpenDialogKind::Files);
            assert!(!dialog.multiple);
            assert!(!dialog.picks_folders());
            assert_eq!(dialog.filters.len(), 1);
            assert_eq!(dialog.filters[0].name, "Markdown");
            assert_eq!(dialog.filters[0].extensions, vec!["md", "mdx"]);
        }
        other => return Err(format!("expected OpenDialog request, got {other:?}")),
    }
    assert_eq!(parts.read.call_count(), 0);
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}

#[test]
fn dialog_unavailable_and_invalid_path_extension_map_exact_without_reads() -> Result<(), String> {
    let parts = start_disk_app(Vec::new(), Vec::new(), Vec::new(), None, None)?;
    let mut app = parts.app;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-error", DIALOG_UNAVAILABLE)?;
    assert_eq!(parts.read.call_count(), 0);
    assert_home_ready(&app)?;

    for (path, expected) in [
        ("relative.md", PATH_INVALID),
        ("/tmp/nko-disk/../escape.md", PATH_INVALID),
        ("/tmp/nko-disk/file.txt", EXTENSION),
    ] {
        choose_paths(&mut app, vec![path])?;
        app.press("id:note-home-open-disk-file")?;
        wait_text(&mut app, "id:note-open-error", expected)?;
        assert!(!present(&app, "id:note-open-status")?);
        assert_eq!(parts.read.call_count(), 0);
        assert!(!present(&app, "id:note-tab-1")?);
        assert_home_ready(&app)?;
    }
    Ok(())
}

#[test]
fn disk_open_success_is_clean_bound_escaped_and_browsable() -> Result<(), String> {
    let dir = unique_dir();
    let raw_name = "bad\u{202E}\u{0001}name.md";
    let (path, snapshot) =
        fixture_snapshot(&dir, raw_name, "---\ntitle: x\n---\n\nbody\n".as_bytes());
    let parts = start_disk_app(
        vec![ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot))],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let mut app = parts.app;
    open_disk(&mut app, &path)?;
    assert_eq!(
        view_text(&app, "id:note-doc-title"),
        "bad\\u{202E}\\x01name.md"
    );
    assert_eq!(editor_text(&app), "body\n");
    assert_eq!(memory_source(&app), "---\ntitle: x\n---\n\nbody");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN_BOUND);
    assert_eq!(
        view_text(&app, "id:note-doc-title")
            .matches("\\\\u")
            .count(),
        0
    );
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        DOCUMENT_SOURCE
    );
    assert_eq!(view_text(&app, "id:note-open-disk-notice"), DISK_NOTICE);
    assert!(!present(&app, "id:note-open-copy-notice")?);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), BOUND_CLEAN_REASON);
    assert!(!app.screen().enabled("id:note-save")?);
    assert_eq!(
        view_text(&app, "id:note-tab-1"),
        "#1 bad\\u{202E}\\x01name.md"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-save"))?
            .expect("save node")
            .name,
        SAVE_DISABLED
    );
    for selector in [
        "id:note-open-disk-notice",
        "id:note-dirty-status",
        "id:note-save",
        "id:note-save-reason",
        "id:note-editor",
    ] {
        assert_visible_layout(&app, selector)?;
    }
    assert_eq!(parts.read.call_count(), 1);
    let calls = parts.read.calls();
    assert_eq!(calls[0].attempt, 1);
    assert_eq!(calls[0].target, OsString::from(path.clone()));
    assert_eq!(parts.selected.call_count(), 0);
    assert_eq!(parts.existing.call_count(), 0);
    Ok(())
}

#[test]
fn all_non_read_outcomes_map_exact_and_cancel_uses_status() -> Result<(), String> {
    let dir = unique_dir();
    let (path, _) = fixture_snapshot(&dir, "target.md", b"body");
    let outcomes = [
        (SelectedFileReadOutcome::Missing, MISSING),
        (SelectedFileReadOutcome::Unsafe, UNSAFE),
        (SelectedFileReadOutcome::UnsafePath, UNSAFE_PATH),
        (SelectedFileReadOutcome::ParentMissing, PARENT_MISSING),
        (SelectedFileReadOutcome::ParentNotDirectory, PARENT_NOT_DIR),
        (SelectedFileReadOutcome::TooLarge, TOO_LARGE),
        (SelectedFileReadOutcome::Changed, CHANGED),
        (SelectedFileReadOutcome::PermissionDenied, PERMISSION),
        (SelectedFileReadOutcome::Unsupported, UNSUPPORTED),
        (SelectedFileReadOutcome::Unavailable, FAILED),
        (SelectedFileReadOutcome::Failed, FAILED),
    ];
    let steps = outcomes
        .iter()
        .map(|(outcome, _)| ReadStep::Immediate(outcome.clone()))
        .chain(std::iter::once(ReadStep::Immediate(
            SelectedFileReadOutcome::Cancelled,
        )))
        .collect();
    let parts = start_disk_app(steps, Vec::new(), Vec::new(), None, None)?;
    let mut app = parts.app;
    app.wait_for("id:page-home")?;
    choose_paths(&mut app, vec![path.as_str()])?;
    for (index, (_, expected)) in outcomes.iter().enumerate() {
        app.press("id:note-home-open-disk-file")?;
        wait_text(&mut app, "id:note-open-error", expected)?;
        assert!(!present(&app, "id:note-open-status")?);
        assert!(!present(&app, "id:note-tab-1")?);
        assert!(!present(&app, "id:note-editor")?);
        assert_eq!(parts.read.call_count(), index + 1);
        assert_home_ready(&app)?;
    }
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-status", CANCELLED)?;
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert_eq!(parts.read.call_count(), outcomes.len() + 1);
    assert_home_ready(&app)?;
    assert_eq!(parts.selected.call_count(), 0);
    assert_eq!(parts.existing.call_count(), 0);
    Ok(())
}

fn open_disk_error(app: &mut Headless, path: &str, expected: &str) -> Result<(), String> {
    click_disk_open(app, path)?;
    wait_text(app, "id:note-open-error", expected)?;
    assert!(!present(app, "id:note-open-pending")?);
    assert!(!present(app, "id:note-open-reading")?);
    assert!(!present(app, "id:note-editor")?);
    assert_home_ready(app)?;
    Ok(())
}

#[test]
fn invalid_utf8_nul_and_ticket_or_sequence_exhaustion_fail_closed() -> Result<(), String> {
    let dir = unique_dir();
    for (name, bytes) in [("bad.md", &b"\xFF\xFE"[..]), ("nul.md", &b"a\0b"[..])] {
        let (path, _) = fixture_snapshot(&dir, name, bytes);
        let real = read_outcome(&path);
        let parts = start_disk_app(
            vec![ReadStep::Immediate(real)],
            Vec::new(),
            Vec::new(),
            None,
            None,
        )?;
        let mut app = parts.app;
        open_disk_error(&mut app, &path, INVALID_TEXT)?;
        assert!(!present(&app, "id:note-tab-1")?);
    }

    let (path, snapshot) = fixture_snapshot(&dir, "ok.md", b"ok");
    let ticket = start_disk_app(Vec::new(), Vec::new(), Vec::new(), Some(u64::MAX), None)?;
    let mut app = ticket.app;
    app.wait_for("id:page-home")?;
    choose_paths(&mut app, vec![path.as_str()])?;
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-error", TICKET_EXHAUSTED)?;
    assert!(app.screen().file_requests().is_empty());
    assert_eq!(ticket.read.call_count(), 0);

    let seq = start_disk_app(
        vec![ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot))],
        Vec::new(),
        Vec::new(),
        None,
        Some((u64::MAX, 0)),
    )?;
    let mut app = seq.app;
    open_disk_error(&mut app, &path, SEQUENCE_EXHAUSTED)?;
    assert!(!present(&app, "id:note-tab-1")?);
    assert_eq!(seq.read.call_count(), 1);
    Ok(())
}

#[test]
fn same_path_second_open_activates_without_reread_or_state_change() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "same.md", b"original");
    let baseline = snapshot.baseline().clone();
    let parts = start_disk_app(
        vec![
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot)),
            ReadStep::Immediate(SelectedFileReadOutcome::Changed),
        ],
        Vec::new(),
        vec![ExistingStep::Immediate(Outcome::Changed)],
        None,
        None,
    )?;
    let mut app = parts.app;
    open_disk(&mut app, &path)?;
    replace_editor(&mut app, "edited")?;
    let title = view_text(&app, "id:note-doc-title");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 same.md •");
    go_home(&mut app)?;
    choose_paths(&mut app, vec![path.as_str()])?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "edited");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    assert_eq!(view_text(&app, "id:note-doc-title"), title);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 same.md •");
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(parts.read.call_count(), 1, "path hit must not reread");
    assert_eq!(parts.existing.call_count(), 0);

    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-error", SAVE_CHANGED)?;
    let calls = parts.existing.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].baseline, baseline);
    assert_eq!(calls[0].target, OsString::from(path));
    assert_eq!(parts.selected.call_count(), 0);
    Ok(())
}

#[test]
fn hardlink_object_alias_activates_and_registers_alias_path_without_overwrite() -> Result<(), String>
{
    let dir = unique_dir();
    let path_a = fixture_file(&dir, "a.md", b"shared");
    let path_b = dir.join("b.md");
    std::fs::hard_link(&path_a, &path_b).expect("hardlink alias");
    let path_b = path_b.to_str().expect("utf8 alias").to_owned();
    let snap_a = snapshot_of(&path_a);
    let snap_b = snapshot_of(&path_b);
    assert_eq!(
        snap_a.object(),
        snap_b.object(),
        "hardlinks share object id"
    );
    let baseline = snap_a.baseline().clone();
    let parts = start_disk_app(
        vec![
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snap_a.clone())),
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snap_b.clone())),
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snap_b)),
        ],
        Vec::new(),
        vec![
            ExistingStep::Immediate(Outcome::Changed),
            ExistingStep::Immediate(Outcome::Missing),
        ],
        None,
        None,
    )?;
    let mut app = parts.app;
    open_disk(&mut app, &path_a)?;
    replace_editor(&mut app, "a-edit")?;
    go_home(&mut app)?;
    open_disk(&mut app, &path_b)?;
    assert_eq!(editor_text(&app), "a-edit");
    assert_eq!(view_text(&app, "id:note-doc-title"), "a.md");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 a.md •");
    assert!(!present(&app, "id:note-tab-2")?);
    assert_eq!(parts.read.call_count(), 2);
    assert_eq!(parts.existing.call_count(), 0);

    go_home(&mut app)?;
    open_disk(&mut app, &path_b)?;
    assert_eq!(
        parts.read.call_count(),
        2,
        "alias path registration avoids reread"
    );
    assert_eq!(editor_text(&app), "a-edit");
    assert!(!present(&app, "id:note-tab-2")?);

    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-error", SAVE_CHANGED)?;
    assert_eq!(parts.existing.calls()[0].baseline, baseline);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:note-tab-1")?);
    open_disk(&mut app, &path_b)?;
    assert_eq!(parts.read.call_count(), 3, "closed aliases are read again");
    assert_eq!(editor_text(&app), "shared");
    assert_eq!(view_text(&app, "id:note-doc-title"), "b.md");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 b.md");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN_BOUND);
    replace_editor(&mut app, "b-edit")?;
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-error", SAVE_MISSING)?;
    let calls = parts.existing.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].baseline, snap_a.baseline().clone());
    assert_eq!(calls[1].target, OsString::from(path_b));
    Ok(())
}

#[test]
fn hardlink_format_conflict_writes_no_mapping_and_keeps_existing_session() -> Result<(), String> {
    let dir = unique_dir();
    let path_md = fixture_file(&dir, "same.md", b"content");
    let path_mdx = dir.join("same.mdx");
    std::fs::hard_link(&path_md, &path_mdx).expect("hardlink with different extension");
    let path_mdx = path_mdx.to_str().expect("utf8 alias").to_owned();
    let snap_md = snapshot_of(&path_md);
    let snap_mdx = snapshot_of(&path_mdx);
    assert_eq!(snap_md.object(), snap_mdx.object());
    let parts = start_disk_app(
        vec![
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snap_md)),
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snap_mdx.clone())),
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snap_mdx)),
        ],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let mut app = parts.app;
    open_disk(&mut app, &path_md)?;
    replace_editor(&mut app, "keep")?;
    go_home(&mut app)?;
    open_disk_error(&mut app, &path_mdx, FORMAT_CONFLICT)?;
    assert_eq!(parts.read.call_count(), 2);
    // A second attempt still conflicts and must read again, proving the
    // conflicting alias path was never mapped to the existing tab.
    choose_paths(&mut app, vec![path_mdx.as_str()])?;
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-error", FORMAT_CONFLICT)?;
    assert_eq!(parts.read.call_count(), 3);
    assert!(!present(&app, "id:note-tab-2")?);
    choose_paths(&mut app, vec![path_md.as_str()])?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(
        parts.read.call_count(),
        3,
        "original path still maps to its tab"
    );
    assert_eq!(editor_text(&app), "keep");
    assert_eq!(view_text(&app, "id:note-doc-title"), "same.md");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 same.md •");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    assert_eq!(parts.existing.call_count(), 0);
    Ok(())
}

#[test]
fn different_objects_same_basename_create_two_tabs() -> Result<(), String> {
    let dir = unique_dir();
    let dir_a = dir.join("one");
    let dir_b = dir.join("two");
    std::fs::create_dir_all(&dir_a).expect("dir a");
    std::fs::create_dir_all(&dir_b).expect("dir b");
    let (path_a, snap_a) = fixture_snapshot(&dir_a, "note.md", b"first");
    let (path_b, snap_b) = fixture_snapshot(&dir_b, "note.md", b"second");
    assert_ne!(snap_a.object(), snap_b.object());
    let parts = start_disk_app(
        vec![
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snap_a)),
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snap_b)),
        ],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let mut app = parts.app;
    open_disk(&mut app, &path_a)?;
    go_home(&mut app)?;
    open_disk(&mut app, &path_b)?;
    assert_eq!(editor_text(&app), "second");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 note.md");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 note.md");
    assert_eq!(view_text(&app, "id:note-doc-title"), "note.md");
    assert_eq!(parts.read.call_count(), 2);
    Ok(())
}

#[test]
fn bound_save_on_disk_tab_checks_without_ever_writing_and_maps_all_outcomes() -> Result<(), String>
{
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "bound.md", b"base");
    let baseline = snapshot.baseline().clone();
    let outcomes = [
        (Outcome::MatchesBaseline, REPLACE_UNAVAILABLE),
        (Outcome::Changed, SAVE_CHANGED),
        (Outcome::Missing, SAVE_MISSING),
        (Outcome::Unsafe, PREFLIGHT_UNSAFE),
        (Outcome::ParentMissing, SAVE_PARENT_MISSING),
        (Outcome::ParentNotDirectory, SAVE_PARENT_NOT_DIR),
        (Outcome::UnsafePath, SAVE_UNSAFE_PATH),
        (Outcome::PermissionDenied, SAVE_PERMISSION),
        (Outcome::Unsupported, SAVE_UNSUPPORTED),
        (Outcome::Unavailable, SAVE_OS_ERROR),
        (Outcome::Failed, SAVE_OS_ERROR),
        (Outcome::Cancelled, SAVE_CANCELLED),
    ];
    let existing_steps = outcomes
        .iter()
        .map(|(outcome, _)| ExistingStep::Immediate(*outcome))
        .collect();
    let parts = start_disk_app(
        vec![ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot))],
        Vec::new(),
        existing_steps,
        None,
        None,
    )?;
    let mut app = parts.app;
    open_disk(&mut app, &path)?;
    replace_editor(&mut app, "changed")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_ENABLED);
    assert!(!present(&app, "id:note-save-reason")?);
    for (index, (_, expected)) in outcomes.iter().enumerate() {
        app.press("id:note-save")?;
        wait_text(&mut app, "id:note-save-error", expected)?;
        assert_eq!(parts.existing.call_count(), index + 1);
        assert_eq!(parts.selected.call_count(), 0);
        assert_eq!(view_text(&app, "id:note-save"), SAVE_ENABLED);
        assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    }
    let calls = parts.existing.calls();
    assert!(calls.iter().all(|call| call.baseline == baseline));
    assert!(
        calls
            .iter()
            .all(|call| call.target == OsString::from(path.clone()))
    );
    assert_eq!(parts.selected.call_count(), 0, "bound save never writes");
    assert_eq!(parts.replace.call_count(), 1);
    let replaced = parts.replace.calls();
    assert_eq!(replaced[0].target, OsString::from(path));
    assert_eq!(replaced[0].baseline, baseline);
    assert_eq!(replaced[0].bytes, b"changed");
    assert!(!present(&app, "id:note-save-status")?);
    Ok(())
}

#[test]
fn real_disk_open_and_bound_save_replaces_then_refuses_changed_and_missing() -> Result<(), String> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = unique_dir();
    let path = fixture_file(&dir, "real.md", b"original");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).expect("mode");
    let before_inode = std::fs::metadata(&path).expect("meta").ino();
    let mut app = start_real_disk_app(&path)?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "original");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN_BOUND);
    replace_editor(&mut app, "edited")?;
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-status", REPLACE_SAVED)?;
    assert_eq!(std::fs::read(&path).expect("replaced bytes"), b"edited");
    let after = std::fs::metadata(&path).expect("meta after");
    assert_eq!(after.permissions().mode() & 0o777, 0o640);
    assert_ne!(after.ino(), before_inode);
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN_BOUND);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 real.md");

    replace_editor(&mut app, "second")?;
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-status", REPLACE_SAVED)?;
    assert_eq!(std::fs::read(&path).expect("second replace"), b"second");
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 1);

    std::fs::write(&path, b"external").expect("external change");
    replace_editor(&mut app, "newer")?;
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-error", SAVE_CHANGED)?;
    assert_eq!(std::fs::read(&path).expect("external kept"), b"external");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);

    std::fs::remove_file(&path).expect("remove fixture");
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-error", SAVE_MISSING)?;
    assert!(!Path::new(&path).exists());
    Ok(())
}

#[test]
fn real_hardlink_disk_tab_bound_save_is_unsafe_and_never_writes() -> Result<(), String> {
    let dir = unique_dir();
    let path_a = fixture_file(&dir, "link.md", b"shared");
    let path_b = dir.join("alias.md");
    std::fs::hard_link(&path_a, &path_b).expect("hardlink alias");
    let mut app = start_real_disk_app(&path_a)?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    replace_editor(&mut app, "edited")?;
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-error", PREFLIGHT_UNSAFE)?;
    assert_eq!(std::fs::read(&path_a).expect("unchanged"), b"shared");
    assert_eq!(std::fs::read(&path_b).expect("alias unchanged"), b"shared");
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 2);
    Ok(())
}

#[test]
fn real_disk_replace_failure_keeps_dirty_retries_and_reopens_with_new_bytes() -> Result<(), String>
{
    use std::os::unix::fs::PermissionsExt;
    struct RestoreDir(std::path::PathBuf);
    impl Drop for RestoreDir {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700));
        }
    }
    let dir = unique_dir();
    let path = fixture_file(&dir, "retry.md", b"base");
    let mut app = start_real_disk_app(&path)?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    replace_editor(&mut app, "retry payload")?;

    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).expect("close dir");
    let _restore = RestoreDir(dir.clone());
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-error", REPLACE_PERMISSION)?;
    assert_eq!(std::fs::read(&path).expect("unchanged"), b"base");
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 retry.md •");
    assert!(!present(&app, "id:note-save-status")?);

    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("open dir");
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-status", REPLACE_SAVED)?;
    assert_eq!(std::fs::read(&path).expect("replaced"), b"retry payload");
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 1);
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN_BOUND);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:page-home")?;
    open_disk(&mut app, &path)?;
    assert_eq!(editor_text(&app), "retry payload");
    assert_eq!(view_text(&app, "id:note-dirty-status"), CLEAN_BOUND);
    replace_editor(&mut app, "after reopen")?;
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-status", REPLACE_SAVED)?;
    assert_eq!(
        std::fs::read(&path).expect("reopened replace"),
        b"after reopen"
    );
    assert_eq!(std::fs::read_dir(&dir).expect("dir").count(), 1);
    Ok(())
}

const CLOSE_SAVE_BOUND: &str =
    "Saving changes to an existing file is not available from the close prompt; use Save a copy.";

#[test]
fn disk_tab_save_a_copy_writes_new_file_without_changing_bound_state() -> Result<(), String> {
    use super::super::save_copy::SUCCESS_TEXT;
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "copy-source.md", b"original");
    let baseline = snapshot.baseline().clone();
    let parts = start_disk_app(
        vec![ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot))],
        vec![PortStep::Immediate(
            nekooffice_platform::SelectedFileWriteOutcome::Created,
        )],
        vec![ExistingStep::Immediate(Outcome::Changed)],
        None,
        None,
    )?;
    let mut app = parts.app;
    open_disk(&mut app, &path)?;
    replace_editor(&mut app, "copy payload")?;
    let copy_path = "/tmp/nko-disk-copy-test/copy.md";
    app.on_pick_save_path(Some(PathBuf::from(copy_path)))?;
    app.press("id:note-save-copy")?;
    wait_text(&mut app, "id:note-save-copy-status", SUCCESS_TEXT)?;
    assert_eq!(parts.selected.call_count(), 1);
    let calls = parts.selected.calls();
    assert_eq!(calls[0].target, OsString::from(copy_path));
    assert_eq!(calls[0].bytes, b"copy payload");
    assert_eq!(parts.existing.call_count(), 0);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_ENABLED);
    assert_eq!(view_text(&app, "id:note-open-disk-notice"), DISK_NOTICE);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 copy-source.md •");

    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-error", SAVE_CHANGED)?;
    assert_eq!(parts.selected.call_count(), 1);
    assert_eq!(parts.existing.call_count(), 1);
    assert_eq!(parts.existing.calls()[0].baseline, baseline);
    assert_eq!(parts.existing.calls()[0].target, OsString::from(path));
    Ok(())
}

#[test]
fn disk_tab_close_prompt_is_bound_disabled_and_ctrl_s_uses_bound_branch() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "ctrl-s.md", b"base");
    let baseline = snapshot.baseline().clone();
    let parts = start_disk_app(
        vec![ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot))],
        Vec::new(),
        vec![ExistingStep::Immediate(Outcome::Changed)],
        None,
        None,
    )?;
    let mut app = parts.app;
    open_disk(&mut app, &path)?;
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), BOUND_CLEAN_REASON);
    let requests = app.screen().file_requests().len();
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), BOUND_CLEAN_REASON);
    assert_eq!(app.screen().file_requests().len(), requests);
    assert_eq!(parts.existing.call_count(), 0);
    assert_eq!(parts.selected.call_count(), 0);

    replace_editor(&mut app, "changed by ctrl-s")?;
    app.press_key("mod+s")?;
    wait_text(&mut app, "id:note-save-error", SAVE_CHANGED)?;
    assert_eq!(parts.existing.call_count(), 1);
    assert_eq!(parts.existing.calls()[0].baseline, baseline);
    assert_eq!(parts.selected.call_count(), 0);
    assert_eq!(app.screen().file_requests().len(), requests);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(view_text(&app, "id:note-close-save"), SAVE_DISABLED);
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert!(app.press("id:note-close-save").is_err());
    assert_eq!(
        view_text(&app, "id:note-close-save-reason"),
        CLOSE_SAVE_BOUND
    );
    assert!(app.screen().enabled("id:note-close-save-copy")?);
    assert!(app.screen().enabled("id:note-close-discard")?);
    assert!(app.screen().enabled("id:note-close-cancel")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 ctrl-s.md •");
    assert_eq!(parts.existing.call_count(), 1);
    assert_eq!(parts.selected.call_count(), 0);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor_text(&app), "changed by ctrl-s");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY_BOUND);
    Ok(())
}
