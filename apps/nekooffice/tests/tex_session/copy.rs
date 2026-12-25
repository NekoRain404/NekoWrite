use super::copy_support::*;
use super::save_support::*;
use super::support::*;
use super::*;
use nekooffice_platform::SelectedFileWriteOutcome;
use nsh_core::file_dialog::FileRequest;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};

const COPY_LABEL: &str = "Save a copy…";
const COPY_PENDING: &str = "Waiting for a new file path…";
const COPY_RUNNING: &str = "Saving a copy…";
const COPY_SAVED: &str = "A copy of the source at the time this action started was saved to the selected new file. This tab and its save state were not changed.";
const COPY_CANCELLED: &str = "Save copy cancelled; no file was written.";
const COPY_NOT_STARTED: &str = "The copy could not be started; no file was written.";
const NOT_TEX: &str = "The selected file name must end in .tex; no file was written.";

#[test]
fn button_dialog_shape_and_success_are_exact_for_unbound_clean() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    assert!(!present(&app, "id:tex-save-copy")?);
    new_tex(&mut app)?;
    assert_eq!(text(&app, "id:tex-save-copy"), COPY_LABEL);
    assert!(enabled(&app, "id:tex-save-copy")?);
    assert_eq!(text(&app, "id:tex-save"), "Save…");

    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_SAVED)?;
    let dialogs: Vec<_> = app
        .screen()
        .file_requests()
        .iter()
        .filter_map(|request| match request {
            FileRequest::SaveDialog(dialog) => Some(dialog.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(dialogs.len(), 1);
    assert_eq!(dialogs[0].title.as_deref(), Some("Save a copy"));
    assert_eq!(dialogs[0].button_label.as_deref(), Some("Save a copy"));
    assert_eq!(dialogs[0].file_name.as_deref(), Some("Untitled.tex"));
    assert_eq!(dialogs[0].filters.len(), 1);
    assert_eq!(dialogs[0].filters[0].name, "LaTeX");
    assert_eq!(dialogs[0].filters[0].extensions, vec!["tex"]);

    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX");
    assert_eq!(
        text(&app, "id:tex-source-badge"),
        "LaTeX source — memory only"
    );
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);
    assert_eq!(text(&app, "id:tex-save"), "Save…");
    assert!(enabled(&app, "id:tex-save")?);
    assert!(!present(&app, "id:tex-save-reason")?);
    assert!(enabled(&app, "id:tex-save-copy")?);
    for selector in [
        "id:note-save",
        "id:note-save-copy",
        "id:note-rename",
        "id:note-history",
        "id:tex-rename",
        "id:tex-history",
    ] {
        assert!(!present(&app, selector)?, "{selector}");
    }
    Ok(())
}

#[test]
fn copy_writes_exact_bom_crlf_source_and_preserves_literal_tab_state() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    begin_open_latex(&mut app)?;
    let raw = "\u{feff}\\unknown{文}\r\nline\rlast\nno-final".as_bytes();
    app.answer_pick(vec![picked_tex("chapter.tex", raw)])?;
    app.wait_for("id:tex-editor")?;

    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_SAVED)?;
    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].bytes, raw);
    assert!(calls[0].attempt > 0);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 chapter.tex");
    assert_eq!(
        text(&app, "id:tex-source-badge"),
        "LaTeX source — memory only"
    );
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);
    assert_eq!(text(&app, "id:tex-save"), "Save…");
    assert!(enabled(&app, "id:tex-save")?);
    Ok(())
}

#[test]
fn copy_of_dirty_edit_keeps_dirty_and_writes_click_time_bytes() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut app)?;
    paste(&mut app, "body")?;
    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_SAVED)?;
    assert_eq!(fake.calls()[0].bytes, b"body");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert!(present(&app, "id:tex-source-badge")?);
    assert!(enabled(&app, "id:tex-save")?);
    Ok(())
}

#[test]
fn copy_of_empty_source_writes_zero_bytes() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut app)?;
    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_SAVED)?;
    assert_eq!(fake.calls()[0].bytes, b"");
    assert_eq!(
        text(&app, "id:tex-source-badge"),
        "LaTeX source — memory only"
    );
    Ok(())
}

#[test]
fn edit_during_worker_writes_captured_bytes_and_keeps_later_edit() -> Result<(), String> {
    let gate = Gate::new();
    let fake = ScriptedSavePort::new(vec![PortStep::Blocked {
        gate: gate.clone(),
        creation: created(),
    }]);
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut app)?;
    paste(&mut app, "old")?;
    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    app.wait_for("id:tex-save-copy-running")?;
    assert_eq!(text(&app, "id:tex-save-copy-running"), COPY_RUNNING);
    assert!(gate.wait_entered(Duration::from_secs(5)));
    paste(&mut app, "newer")?;
    assert_eq!(editor(&app), "oldnewer");
    assert!(present(&app, "id:tex-save-copy-running")?);
    gate.release();
    wait_copy_status(&mut app, COPY_SAVED)?;
    assert_eq!(fake.calls()[0].bytes, b"old");
    assert_eq!(editor(&app), "oldnewer");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    Ok(())
}

#[test]
fn dialog_cancel_unavailable_and_invalid_paths_write_nothing() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Panic]);
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut app)?;
    app.on_pick_save_path(None)?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_CANCELLED)?;
    assert_eq!(fake.call_count(), 0);

    let mut failed = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut failed)?;
    failed.press("id:tex-save-copy")?;
    wait_copy_error(&mut failed, COPY_NOT_STARTED)?;
    assert_eq!(fake.call_count(), 0);

    for (path, expected) in [
        ("/tmp/not-tex.md", NOT_TEX),
        ("/tmp/../escape.tex", COPY_NOT_STARTED),
        ("/tmp/trailing.tex/", COPY_NOT_STARTED),
    ] {
        copy_to(&mut app, &PathBuf::from(path))?;
        app.press("id:tex-save-copy")?;
        wait_copy_error(&mut app, expected)?;
        assert_eq!(fake.call_count(), 0, "{path}");
        assert_eq!(text(&app, "id:tex-save-copy"), COPY_LABEL);
        assert!(enabled(&app, "id:tex-save-copy")?);
    }
    Ok(())
}

#[test]
fn pending_blocks_tab_switch_new_close_and_window_until_worker_settles() -> Result<(), String> {
    let gate = Gate::new();
    let fake = ScriptedSavePort::new(vec![PortStep::Blocked {
        gate: gate.clone(),
        creation: created(),
    }]);
    let mut app = start_english_with_copy_port(Arc::new(fake), None)?;
    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    go_home(&mut app)?;
    app.press("id:note-home-new-latex")?;
    app.wait_for("id:tex-editor")?;
    paste(&mut app, "tex-body")?;
    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    app.wait_for("id:tex-save-copy-running")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    assert!(!enabled(&app, "id:tex-save-copy")?);
    assert!(!enabled(&app, "id:tex-save")?);
    assert!(!present(&app, "id:tex-save-pending")?);

    let _ = app.press("id:note-tab-1");
    assert!(present(&app, "id:tex-editor")?);
    assert_eq!(editor(&app), "tex-body");
    app.press_key("mod+tab")?;
    assert!(present(&app, "id:tex-editor")?);
    app.press_key("mod+n")?;
    assert!(!present(&app, "id:note-tab-3")?);
    app.press_key("mod+w")?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-2")?);
    assert_eq!(
        text(&app, "id:note-close-blocked"),
        "Close cannot complete while a save is in progress; wait for the save to finish."
    );
    app.press_window_close("main")?;
    app.next_change(Duration::from_millis(20))?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(present(&app, "id:tex-editor")?);

    gate.release();
    wait_copy_status(&mut app, COPY_SAVED)?;
    assert!(!present(&app, "id:tex-save-pending")?);
    assert!(enabled(&app, "id:tex-save")?);
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    Ok(())
}

#[test]
fn note_active_has_no_tex_copy_action() -> Result<(), String> {
    let fake = ScriptedSavePort::new(Vec::new());
    let mut app = start_english_with_copy_port(Arc::new(fake), None)?;
    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    assert!(!present(&app, "id:tex-save-copy")?);
    assert!(present(&app, "id:note-save-copy")?);
    Ok(())
}

#[test]
fn bound_dirty_copy_writes_current_bytes_without_rebinding() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![
        PortStep::Immediate(created()),
        PortStep::Immediate(created()),
    ]);
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut app)?;
    paste(&mut app, "body")?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-bound-dirty.tex")))?;
    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-status",
        "Saved to the selected file.",
    )?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 nko-bound-dirty.tex");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN_SAVED);
    paste(&mut app, "more")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert!(enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save"), "Save");

    copy_to(&mut app, &PathBuf::from("/tmp/nko-bound-dirty-copy.tex"))?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_SAVED)?;
    assert_eq!(fake.calls()[1].bytes, b"bodymore");
    assert_eq!(text(&app, "id:note-tab-1"), "#1 nko-bound-dirty.tex •");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert!(enabled(&app, "id:tex-save")?);
    assert!(!present(&app, "id:tex-save-reason")?);
    Ok(())
}

#[test]
fn copy_result_clears_on_edit_and_page_change() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![
        PortStep::Immediate(created()),
        PortStep::Immediate(not_created(SelectedFileWriteOutcome::TargetExists)),
    ]);
    let mut app = start_english_with_copy_port(Arc::new(fake), None)?;
    new_tex(&mut app)?;
    paste(&mut app, "body")?;
    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_SAVED)?;
    assert!(present(&app, "id:tex-save-copy-status")?);
    paste(&mut app, "!")?;
    assert!(!present(&app, "id:tex-save-copy-status")?);
    assert!(!present(&app, "id:tex-save-copy-error")?);

    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    wait_copy_error(
        &mut app,
        "The selected file already exists; nothing was overwritten.",
    )?;
    assert!(present(&app, "id:tex-save-copy-error")?);
    go_home(&mut app)?;
    assert!(!present(&app, "id:tex-save-copy-error")?);
    assert!(!present(&app, "id:tex-save-copy-status")?);
    Ok(())
}

#[test]
fn live_locale_updates_copy_action_and_running_but_not_literal_title() -> Result<(), String> {
    let gate = Gate::new();
    let fake = ScriptedSavePort::new(vec![PortStep::Blocked {
        gate: gate.clone(),
        creation: created(),
    }]);
    let tag = Arc::new(Mutex::new("ja".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let mut app = start_mutable_with_save_port(tag.clone(), calls, Arc::new(fake))?;
    begin_open_latex(&mut app)?;
    app.answer_pick(vec![picked_tex("chapter.tex", b"body")])?;
    app.wait_for("id:tex-editor")?;
    wait_text(&mut app, "id:tex-save-copy", "コピーを保存…")?;
    copy_to(&mut app, &unused_path())?;
    app.press("id:tex-save-copy")?;
    app.wait_for("id:tex-save-copy-running")?;
    wait_text(
        &mut app,
        "id:tex-save-copy-running",
        "コピーを保存しています…",
    )?;
    switch_locale(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:tex-save-copy-running", "正在保存副本…")?;
    wait_text(&mut app, "id:tex-save-copy", "另存为副本…")?;
    gate.release();
    wait_text(
        &mut app,
        "id:tex-save-copy-status",
        "已将此操作开始时源内容的副本保存到所选新文件。此标签页及其保存状态未更改。",
    )?;
    switch_locale(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:tex-save-copy-status",
        "この操作を開始した時点のソースのコピーを、選択した新しいファイルに保存しました。このタブと保存状態は変更されていません。",
    )?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 chapter.tex");
    Ok(())
}

#[test]
fn prompt_disables_tex_copy_in_panel_and_has_no_copy_control_in_prompt() -> Result<(), String> {
    let fake = ScriptedSavePort::new(Vec::new());
    let mut app = start_english_with_copy_port(Arc::new(fake.clone()), None)?;
    new_tex(&mut app)?;
    paste(&mut app, "draft")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(present(&app, "id:tex-save-copy")?);
    assert!(!enabled(&app, "id:tex-save-copy")?);
    assert!(!present(&app, "id:note-close-save-copy")?);
    assert!(present(&app, "id:note-close-discard")?);
    assert!(present(&app, "id:note-close-cancel")?);
    let requests = app.screen().file_requests().len();
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(fake.call_count(), 0);
    assert_eq!(app.screen().file_requests().len(), requests);
    assert_eq!(text(&app, "id:tex-save-copy"), COPY_LABEL);
    assert!(enabled(&app, "id:tex-save-copy")?);
    Ok(())
}

#[test]
fn copy_pending_text_renders_before_immediate_answer() -> Result<(), String> {
    let fake = ScriptedSavePort::new(Vec::new());
    let mut app = start_english_with_copy_port(Arc::new(fake), None)?;
    new_tex(&mut app)?;
    app.on_pick_save_path(None)?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    app.observe(move |_step, batch| {
        for item in &batch.items {
            if let nsh_core::MountItem::Text { text, .. } = item {
                sink.lock().expect("observe").push(text.text.to_string());
            }
        }
    });
    app.press("id:tex-save-copy")?;
    wait_copy_status(&mut app, COPY_CANCELLED)?;
    assert!(
        seen.lock()
            .expect("observe")
            .iter()
            .any(|text| text == COPY_PENDING),
        "pending copy must render before immediate answer"
    );
    Ok(())
}
