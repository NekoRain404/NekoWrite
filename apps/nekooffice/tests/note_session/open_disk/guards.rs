use super::*;
use std::sync::Mutex;

use nsh_core::ImageData;
use nsh_core::PasteEvent;
use nsh_core::picker::PickedFile;

fn wait_until<F: FnMut(&Headless) -> bool>(
    app: &mut Headless,
    mut condition: F,
    what: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if condition(app) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {what}"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn blocked_app(gate: &Arc<Gate>, snapshot: SelectedFileReadSnapshot) -> Result<AppParts, String> {
    start_disk_app(
        vec![ReadStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileReadOutcome::Read(snapshot),
        }],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )
}

fn start_reading(app: &mut Headless, path: &str) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    choose_paths(app, vec![path])?;
    app.press("id:note-home-open-disk-file")?;
    wait_text(app, "id:note-open-reading", READING)?;
    Ok(())
}

#[test]
fn dialog_pending_is_rendered_and_reading_disables_home_actions() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "pending.md", b"body");
    let gate = Gate::new();
    let parts = blocked_app(&gate, snapshot)?;
    let _release = ReleaseOnDrop(gate.clone());
    let mut app = parts.app;
    app.wait_for("id:page-home")?;
    choose_paths(&mut app, vec![path.as_str()])?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    app.observe(move |_step, batch| {
        for item in &batch.items {
            if let nsh_core::MountItem::Text { text, .. } = item {
                sink.lock().expect("observe").push(text.text.to_string());
            }
        }
    });
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-reading", READING)?;
    assert!(parts.read.wait_calls(1, Duration::from_secs(5)));
    {
        let seen = seen.lock().expect("observe");
        assert!(
            seen.iter().any(|text| text.contains(PENDING)),
            "dialog pending text must render before the auto answer: {seen:?}"
        );
        assert!(seen.iter().any(|text| text.contains(READING)));
    }
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    for selector in [
        "id:note-home-new-md",
        "id:note-home-new-mdx",
        "id:note-home-open-disk-file",
        "id:note-home-open-file",
    ] {
        assert!(
            !app.screen().enabled(selector)?,
            "{selector} disabled while reading"
        );
        let _ = app.press(selector);
    }
    assert_eq!(parts.read.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), 1);
    assert!(!present(&app, "id:note-tab-1")?);

    gate.release();
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "body");
    Ok(())
}

#[test]
fn navigation_and_check_panel_cancel_reading_and_drop_late_result() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "nav.md", b"late");
    let gate = Gate::new();
    let parts = blocked_app(&gate, snapshot.clone())?;
    let mut app = parts.app;
    start_reading(&mut app, &path)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!present(&app, "id:note-open-reading")?);
    assert!(parts.read.calls()[0].cancel.is_cancelled());
    gate.release();
    assert!(parts.read.wait_completed(1, Duration::from_secs(5)));
    app.wait(Duration::from_millis(40))?;
    assert!(present(&app, "id:page-templates")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);

    let gate = Gate::new();
    let parts = blocked_app(&gate, snapshot)?;
    let _release = ReleaseOnDrop(gate.clone());
    let mut app = parts.app;
    start_reading(&mut app, &path)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!present(&app, "id:note-open-reading")?);
    assert!(parts.read.calls()[0].cancel.is_cancelled());
    gate.release();
    assert!(parts.read.wait_completed(1, Duration::from_secs(5)));
    app.wait(Duration::from_millis(40))?;
    assert!(present(&app, "id:data-location-panel")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    Ok(())
}

#[test]
fn tab_switch_and_close_cancel_reading_without_touching_tab_state() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "tab.md", b"late");
    let gate = Gate::new();
    let parts = blocked_app(&gate, snapshot.clone())?;
    let mut app = parts.app;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &PasteEvent::new("draft"))?;
    go_home(&mut app)?;
    start_reading(&mut app, &path)?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert!(parts.read.calls()[0].cancel.is_cancelled());
    gate.release();
    assert!(parts.read.wait_completed(1, Duration::from_secs(5)));
    app.wait(Duration::from_millis(40))?;
    assert_eq!(editor_text(&app), "draft");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-open-error")?);

    let gate = Gate::new();
    let parts = blocked_app(&gate, snapshot)?;
    let mut app = parts.app;
    new_note(&mut app, false)?;
    go_home(&mut app)?;
    start_reading(&mut app, &path)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for_gone("id:note-tab-1", Duration::from_secs(2))?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(parts.read.calls()[0].cancel.is_cancelled());
    gate.release();
    assert!(parts.read.wait_completed(1, Duration::from_secs(5)));
    app.wait(Duration::from_millis(40))?;
    assert!(present(&app, "id:page-home")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-open-error")?);
    assert!(!present(&app, "id:note-open-status")?);
    Ok(())
}

#[test]
fn window_close_cancels_reading_and_closes_without_prompt() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "window.md", b"late");
    let gate = Gate::new();
    let parts = blocked_app(&gate, snapshot)?;
    let _release = ReleaseOnDrop(gate.clone());
    let mut app = parts.app;
    start_reading(&mut app, &path)?;
    app.press_window_close("main")?;
    wait_until(
        &mut app,
        |app| app.screen().matches("id:bootstrap-root").is_ok_and(|m| !m),
        "main window to close",
    )?;
    assert!(parts.read.calls()[0].cancel.is_cancelled());
    assert!(!present(&app, "id:note-close-prompt")?);
    gate.release();
    assert!(parts.read.wait_completed(1, Duration::from_secs(5)));
    assert!(app.window_ids()?.is_empty());
    assert!(app.quit());
    Ok(())
}

#[test]
fn busy_lease_from_cancelled_save_copy_reports_busy_then_recovers() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "busy.md", b"busy");
    let gate = Gate::new();
    let parts = start_disk_app(
        vec![ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot))],
        vec![PortStep::Blocked {
            gate: gate.clone(),
            outcome: nekooffice_platform::SelectedFileWriteOutcome::Created,
        }],
        Vec::new(),
        None,
        None,
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    let mut app = parts.app;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &PasteEvent::new("draft"))?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-disk-open-busy-copy.md")))?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(parts.selected.wait_calls(1, Duration::from_secs(5)));
    go_home(&mut app)?;
    assert!(!present(&app, "id:note-save-copy-running")?);
    choose_paths(&mut app, vec![path.as_str()])?;
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-error", BUSY)?;
    assert_eq!(parts.read.call_count(), 0);
    assert!(!present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-reading")?);

    gate.release();
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(parts.read.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 busy.md");
    assert_eq!(parts.selected.call_count(), 1);
    Ok(())
}

#[test]
fn worker_panic_reports_exact_error_and_releases_lease_for_retry() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "panic.md", b"retry");
    let parts = start_disk_app(
        vec![
            ReadStep::Panic,
            ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot)),
        ],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let mut app = parts.app;
    choose_paths(&mut app, vec![path.as_str()])?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-disk-file")?;
    wait_text(&mut app, "id:note-open-error", WORKER_PANIC)?;
    assert!(!present(&app, "id:note-open-pending")?);
    assert!(!present(&app, "id:note-open-reading")?);
    assert!(!present(&app, "id:note-tab-1")?);
    assert_eq!(parts.read.call_count(), 1);
    assert_eq!(parts.selected.call_count(), 0);
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "retry");
    assert_eq!(parts.read.call_count(), 2);
    assert!(!present(&app, "id:note-open-error")?);
    Ok(())
}

#[test]
fn memory_copy_and_disk_open_share_monotonic_ticket_sequence() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "ticket.md", b"ticket");
    let parts = start_disk_app(
        vec![ReadStep::Immediate(SelectedFileReadOutcome::Read(snapshot))],
        Vec::new(),
        Vec::new(),
        None,
        None,
    )?;
    let mut app = parts.app;
    app.wait_for("id:page-home")?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![PickedFile::new(
        "copy.md",
        "text/markdown",
        ImageData::new(b"copy".to_vec()),
    )])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "copy");
    go_home(&mut app)?;
    open_disk(&mut app, &path)?;
    let calls = parts.read.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].attempt, 2,
        "memory copy consumes ticket 1; disk read uses the next shared ticket"
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 copy.md");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 ticket.md");
    Ok(())
}
