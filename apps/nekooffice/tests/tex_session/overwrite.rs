use super::overwrite_support::*;
use super::support::*;
use super::*;
use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome;
use nekooffice_platform::{
    ExistingFileCheckOutcome, LinuxExistingFilePort, LinuxExistingFileReplacePort,
    LinuxSelectedFilePort,
};
use std::sync::Arc;

const SAVED_FIRST: &str = "Saved to the selected file.";
const SAVED_OVERWRITE: &str = "Saved to the file.";
const STILL_DIRTY: &str = "Saved the captured version; newer edits are still unsaved.";
const NO_CHANGES: &str = "No unsaved changes.";

#[test]
fn scripted_overwrite_saves_exact_bytes_without_dialog_and_updates_status() -> Result<(), String> {
    let fixture = ReplaceFixture::new("scripted-success")?;
    let target = fixture.path("doc.tex");
    let next_baseline = fixture.baseline("next-baseline.tex")?;
    let check = ScriptedCheckPort::new(vec![CheckStep::Immediate(
        ExistingFileCheckOutcome::MatchesBaseline,
    )]);
    let replace = ScriptedReplacePort::new(vec![ReplaceStep::Immediate(
        ExistingFileReplaceOutcome::Replaced {
            baseline: next_baseline,
        },
    )]);
    let mut app = start_english_with_ports(
        Arc::new(LinuxSelectedFilePort::new()),
        Arc::new(check.clone()),
        Arc::new(replace.clone()),
    )?;
    new_tex(&mut app)?;
    paste(&mut app, "first")?;
    app.on_pick_save_path(Some(target.clone()))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert_eq!(text(&app, "id:tex-save"), "Save");
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), NO_CHANGES);
    assert_eq!(
        std::fs::read(&target).map_err(|error| error.to_string())?,
        b"first"
    );
    assert_eq!(text(&app, "id:note-tab-1"), "#1 doc.tex");
    assert!(!present(&app, "id:tex-source-badge")?);

    paste(&mut app, "second")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert!(enabled(&app, "id:tex-save")?);
    assert!(!present(&app, "id:tex-save-reason")?);
    assert_eq!(text(&app, "id:tex-save"), "Save");
    let requests_before = app.screen().file_requests().len();
    app.press_key("mod+s")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(replace.call_count(), 1);
    let replace_calls = replace.calls();
    assert_eq!(replace_calls[0].bytes, b"firstsecond");
    assert_eq!(replace_calls[0].target, target.as_os_str());
    assert_eq!(check.call_count(), 1);
    assert_eq!(check.calls()[0].target, target.as_os_str());
    assert_eq!(check.calls()[0].attempt, replace_calls[0].attempt);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 doc.tex");
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), NO_CHANGES);
    assert!(!present(&app, "id:tex-source-badge")?);
    assert!(present(&app, "id:tex-save-copy")?);
    assert!(enabled(&app, "id:tex-save-copy")?);
    for selector in [
        "id:tex-rename",
        "id:tex-history",
        "id:note-save",
        "id:note-save-copy",
        "id:note-rename",
        "id:note-history",
    ] {
        assert!(!present(&app, selector)?, "{selector}");
    }
    Ok(())
}

#[test]
fn edit_during_bound_worker_stays_dirty_and_keeps_updated_baseline() -> Result<(), String> {
    let fixture = ReplaceFixture::new("still-dirty")?;
    let target = fixture.path("doc.tex");
    let gate = Gate::new();
    let next_baseline = fixture.baseline("next-baseline.tex")?;
    let next2_baseline = fixture.baseline("next2-baseline.tex")?;
    let check = ScriptedCheckPort::new(vec![
        CheckStep::Immediate(ExistingFileCheckOutcome::MatchesBaseline),
        CheckStep::Immediate(ExistingFileCheckOutcome::MatchesBaseline),
    ]);
    let replace = ScriptedReplacePort::new(vec![
        ReplaceStep::Blocked {
            gate: gate.clone(),
            outcome: ExistingFileReplaceOutcome::Replaced {
                baseline: next_baseline,
            },
        },
        ReplaceStep::Immediate(ExistingFileReplaceOutcome::Replaced {
            baseline: next2_baseline,
        }),
    ]);
    let mut app = start_english_with_ports(
        Arc::new(LinuxSelectedFilePort::new()),
        Arc::new(check.clone()),
        Arc::new(replace.clone()),
    )?;
    new_tex(&mut app)?;
    paste(&mut app, "captured")?;
    app.on_pick_save_path(Some(target))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;

    paste(&mut app, "before")?;
    app.press("id:tex-save")?;
    app.wait_for("id:tex-save-running")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    paste(&mut app, "newer")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    gate.release();
    wait_text(&mut app, "id:tex-save-status", STILL_DIRTY)?;
    assert_eq!(replace.calls()[0].bytes, b"capturedbefore");
    assert_eq!(text(&app, "id:note-tab-1"), "#1 doc.tex •");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert!(enabled(&app, "id:tex-save")?);
    assert!(!present(&app, "id:tex-save-reason")?);

    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(replace.call_count(), 2);
    assert_eq!(replace.calls()[1].bytes, b"capturedbeforenewer");
    assert_eq!(check.call_count(), 2);
    assert!(check.calls()[1].attempt > check.calls()[0].attempt);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 doc.tex");
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert!(!enabled(&app, "id:tex-save")?);
    Ok(())
}

#[test]
fn real_linux_replace_writes_exact_tex_bytes() -> Result<(), String> {
    let fixture = ReplaceFixture::new("real-replace")?;
    let target = fixture.path("raw.tex");
    let raw = "\u{feff}\\section{A}\r\n\\unknown{文}\rline\nend".as_bytes();
    let mut app = start_english_with_ports(
        Arc::new(LinuxSelectedFilePort::new()),
        Arc::new(LinuxExistingFilePort::new()),
        Arc::new(LinuxExistingFileReplacePort::new()),
    )?;
    begin_open_latex(&mut app)?;
    app.answer_pick(vec![picked_tex("raw.tex", raw)])?;
    app.wait_for("id:tex-editor")?;
    app.on_pick_save_path(Some(target.clone()))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;
    assert_eq!(
        std::fs::read(&target).map_err(|error| error.to_string())?,
        raw
    );

    paste(&mut app, "Z")?;
    let requests_before = app.screen().file_requests().len();
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    let mut expected = raw.to_vec();
    expected.extend_from_slice(b"Z");
    assert_eq!(
        std::fs::read(&target).map_err(|error| error.to_string())?,
        expected
    );
    assert_eq!(text(&app, "id:note-tab-1"), "#1 raw.tex");
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), NO_CHANGES);

    // The returned baseline was adopted: a second overwrite matches it again.
    paste(&mut app, "Y")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    expected.extend_from_slice(b"Y");
    assert_eq!(
        std::fs::read(&target).map_err(|error| error.to_string())?,
        expected
    );
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 raw.tex");
    Ok(())
}

#[test]
fn bound_clean_shortcut_is_noop_without_dialog_or_port() -> Result<(), String> {
    let fixture = ReplaceFixture::new("clean-shortcut")?;
    let target = fixture.path("doc.tex");
    let check = ScriptedCheckPort::new(Vec::new());
    let replace = ScriptedReplacePort::new(Vec::new());
    let mut app = start_english_with_ports(
        Arc::new(LinuxSelectedFilePort::new()),
        Arc::new(check.clone()),
        Arc::new(replace.clone()),
    )?;
    new_tex(&mut app)?;
    paste(&mut app, "body")?;
    app.on_pick_save_path(Some(target))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;
    let requests_before = app.screen().file_requests().len();
    app.press_key("mod+s")?;
    app.next_change(Duration::from_millis(20))?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(check.call_count(), 0);
    assert_eq!(replace.call_count(), 0);
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), NO_CHANGES);
    Ok(())
}

#[test]
fn bound_worker_blocks_tab_cycle_activation_close_and_window_close() -> Result<(), String> {
    let fixture = ReplaceFixture::new("worker-blockers")?;
    let target = fixture.path("doc.tex");
    let gate = Gate::new();
    let baseline = fixture.baseline("next.tex")?;
    let check = ScriptedCheckPort::new(vec![CheckStep::Immediate(
        ExistingFileCheckOutcome::MatchesBaseline,
    )]);
    let replace = ScriptedReplacePort::new(vec![ReplaceStep::Blocked {
        gate: gate.clone(),
        outcome: ExistingFileReplaceOutcome::Replaced { baseline },
    }]);
    let mut app = start_english_with_ports(
        Arc::new(LinuxSelectedFilePort::new()),
        Arc::new(check),
        Arc::new(replace),
    )?;
    new_tex(&mut app)?;
    paste(&mut app, "first")?;
    app.on_pick_save_path(Some(target))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_FIRST)?;
    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:tex-editor")?;

    paste(&mut app, "second")?;
    app.press("id:tex-save")?;
    app.wait_for("id:tex-save-running")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));

    let _ = app.press("id:note-tab-2");
    assert!(present(&app, "id:tex-editor")?);
    app.press_key("mod+tab")?;
    assert!(present(&app, "id:tex-editor")?);
    app.press("id:note-tab-close-1")?;
    assert!(!present(&app, "id:note-close-prompt")?);
    wait_text(
        &mut app,
        "id:note-close-blocked",
        "Close cannot complete while a save is in progress; wait for the save to finish.",
    )?;
    app.press_window_close("main")?;
    app.next_change(Duration::from_millis(20))?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(present(&app, "id:tex-editor")?);
    assert!(present(&app, "id:note-tab-1")?);
    assert!(!present(&app, "id:note-close-prompt")?);

    gate.release();
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    Ok(())
}
