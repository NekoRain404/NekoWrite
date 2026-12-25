use super::save_support::*;
use super::support::*;
use super::*;
use nekooffice_platform::LinuxSelectedFilePort;
use std::path::PathBuf;

const SAVED: &str = "Saved to the selected file.";
const STILL_DIRTY: &str = "Saved the captured version; newer edits are still unsaved.";
const CANCELLED: &str = "Save cancelled; no file was written.";
const BOUND: &str =
    "This file has already been created; further saves are not available in this slice.";
const BOUND_JA: &str = "このファイルは作成済みです。このスライスでは再保存はできません。";

#[test]
fn real_port_first_save_writes_exact_bytes_binds_title_and_blocks_reentry() -> Result<(), String> {
    let dir = TempDir::new("real-first")?;
    let path = dir.path("new.tex");
    let mut app = start_english_with_save_port(Arc::new(LinuxSelectedFilePort::new()))?;
    new_tex(&mut app)?;
    let body = "\\section{文}\nunknown  \\cmd\n";
    paste(&mut app, body)?;
    assert!(enabled(&app, "id:tex-save")?);
    app.on_pick_save_path(Some(path.clone()))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED)?;
    assert_eq!(
        std::fs::read(&path).map_err(|e| e.to_string())?,
        body.as_bytes()
    );
    assert_eq!(text(&app, "id:note-tab-1"), "#1 new.tex");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), BOUND);
    assert_eq!(dir.entries()?, vec!["new.tex"]);
    for selector in [
        "id:note-save",
        "id:note-save-copy",
        "id:note-rename",
        "id:note-history",
    ] {
        assert!(!present(&app, selector)?, "{selector}");
    }

    paste(&mut app, "later")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), BOUND);
    let requests_before = app.screen().file_requests().len();
    app.on_pick_save_path(Some(dir.path("other.tex")))?;
    app.press_key("mod+s")?;
    assert_eq!(app.screen().file_requests().len(), requests_before);
    assert_eq!(
        std::fs::read(&path).map_err(|e| e.to_string())?,
        body.as_bytes()
    );
    assert_eq!(dir.entries()?, vec!["new.tex"]);

    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        text(&app, "id:note-close-prompt-title"),
        "Close #1 new.tex? Unsaved changes will be lost when this tab closes."
    );
    assert!(!present(&app, "id:note-close-save")?);
    assert!(!present(&app, "id:note-close-save-copy")?);
    assert!(present(&app, "id:note-close-cancel")?);
    assert!(present(&app, "id:note-close-discard")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(editor(&app), format!("{body}later"));
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    app.press("id:note-close-discard")?;
    app.wait_for("id:page-home")?;
    assert_eq!(
        std::fs::read(&path).map_err(|e| e.to_string())?,
        body.as_bytes()
    );
    Ok(())
}

#[test]
fn opened_memory_copy_saves_exact_bom_crlf_without_touching_original() -> Result<(), String> {
    let dir = TempDir::new("real-copy")?;
    let source_path = dir.path("source.tex");
    let raw = "\u{feff}\\unknown{文}\r\nline\rlast\nno-final".as_bytes();
    std::fs::write(&source_path, raw).map_err(|e| e.to_string())?;
    let target = dir.path("copy.tex");
    let mut app = start_english_with_save_port(Arc::new(LinuxSelectedFilePort::new()))?;
    begin_open_latex(&mut app)?;
    app.answer_pick(vec![picked_tex("source.tex", raw)])?;
    app.wait_for("id:tex-editor")?;
    app.on_pick_save_path(Some(target.clone()))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED)?;
    assert_eq!(std::fs::read(&target).map_err(|e| e.to_string())?, raw);
    assert_eq!(std::fs::read(&source_path).map_err(|e| e.to_string())?, raw);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 copy.tex");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(dir.entries()?, vec!["copy.tex", "source.tex"]);
    Ok(())
}

#[test]
fn empty_targetless_tex_saves_zero_bytes_via_shortcut() -> Result<(), String> {
    let dir = TempDir::new("real-empty")?;
    let path = dir.path("empty.tex");
    let mut app = start_english_with_save_port(Arc::new(LinuxSelectedFilePort::new()))?;
    new_tex(&mut app)?;
    app.on_pick_save_path(Some(path.clone()))?;
    app.press_key("mod+s")?;
    wait_text(&mut app, "id:tex-save-status", SAVED)?;
    assert_eq!(std::fs::read(&path).map_err(|e| e.to_string())?, b"");
    assert_eq!(text(&app, "id:note-tab-1"), "#1 empty.tex");
    Ok(())
}

#[test]
fn edit_during_worker_saves_captured_bytes_then_binds_still_dirty() -> Result<(), String> {
    let gate = Gate::new();
    let fake = ScriptedSavePort::new(vec![PortStep::Blocked {
        gate: gate.clone(),
        creation: created(),
    }]);
    let mut app = start_english_with_save_port(Arc::new(fake.clone()))?;
    new_tex(&mut app)?;
    paste(&mut app, "captured")?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-still.tex")))?;
    app.press("id:tex-save")?;
    app.wait_for("id:tex-save-running")?;
    assert_eq!(text(&app, "id:tex-save-running"), "Saving…");
    assert!(gate.wait_entered(Duration::from_secs(5)));
    paste(&mut app, "newer")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    gate.release();
    wait_text(&mut app, "id:tex-save-status", STILL_DIRTY)?;
    assert_eq!(fake.calls()[0].bytes, b"captured");
    assert_ne!(fake.calls()[0].attempt, 0);
    assert!(!fake.calls()[0].cancel.is_cancelled());
    assert_eq!(text(&app, "id:note-tab-1"), "#1 nko-still.tex •");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert!(!present(&app, "id:tex-source-badge")?);
    assert!(!enabled(&app, "id:tex-save")?);
    assert_eq!(text(&app, "id:tex-save-reason"), BOUND);
    Ok(())
}

#[test]
fn cancel_dialog_leaves_targetless_retryable_then_save_succeeds() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let mut app = start_english_with_save_port(Arc::new(fake.clone()))?;
    new_tex(&mut app)?;
    paste(&mut app, "retry")?;
    app.on_pick_save_path(None)?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", CANCELLED)?;
    assert_eq!(fake.call_count(), 0);
    assert!(enabled(&app, "id:tex-save")?);
    assert!(present(&app, "id:tex-source-badge")?);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");

    app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-retry.tex")))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(fake.calls()[0].bytes, b"retry");
    assert_eq!(text(&app, "id:note-tab-1"), "#1 nko-retry.tex");
    assert!(!present(&app, "id:tex-source-badge")?);
    Ok(())
}

#[test]
fn real_port_refuses_existing_tex_and_preserves_original_bytes() -> Result<(), String> {
    let dir = TempDir::new("real-exists")?;
    let path = dir.path("existing.tex");
    std::fs::write(&path, b"original-bytes").map_err(|e| e.to_string())?;
    let mut app = start_english_with_save_port(Arc::new(LinuxSelectedFilePort::new()))?;
    new_tex(&mut app)?;
    paste(&mut app, "replacement")?;
    app.on_pick_save_path(Some(path.clone()))?;
    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-error",
        "The selected file already exists; nothing was overwritten.",
    )?;
    assert_eq!(
        std::fs::read(&path).map_err(|e| e.to_string())?,
        b"original-bytes"
    );
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert!(present(&app, "id:tex-source-badge")?);
    assert!(enabled(&app, "id:tex-save")?);
    Ok(())
}

#[test]
fn ctrl_s_routes_note_to_note_and_tex_to_tex() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![
        PortStep::Immediate(created()),
        PortStep::Immediate(created()),
    ]);
    let mut app = start_english_with_save_port(Arc::new(fake.clone()))?;
    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-note-save.md")))?;
    app.press_key("mod+s")?;
    wait_text(&mut app, "id:note-save-status", SAVED)?;
    assert_eq!(fake.call_count(), 1);

    go_home(&mut app)?;
    app.press("id:note-home-new-latex")?;
    app.wait_for("id:tex-editor")?;
    paste(&mut app, "tex")?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/nko-tex-save.tex")))?;
    app.press_key("mod+s")?;
    wait_text(&mut app, "id:tex-save-status", SAVED)?;
    assert_eq!(fake.call_count(), 2);
    let calls = fake.calls();
    assert_eq!(
        calls[0].target,
        std::ffi::OsString::from("/tmp/nko-note-save.md")
    );
    assert_eq!(
        calls[1].target,
        std::ffi::OsString::from("/tmp/nko-tex-save.tex")
    );
    assert_eq!(calls[1].bytes, b"tex");
    Ok(())
}

#[test]
fn save_dialog_shape_and_pending_copy_are_exact() -> Result<(), String> {
    let fake = ScriptedSavePort::new(Vec::new());
    let mut app = start_english_with_save_port(Arc::new(fake.clone()))?;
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
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", CANCELLED)?;
    assert!(
        seen.lock()
            .expect("observe")
            .iter()
            .any(|text| text == "Waiting for a save location…"),
        "pending copy must render before the answered dialog result"
    );
    let dialogs: Vec<_> = app
        .screen()
        .file_requests()
        .iter()
        .filter_map(|request| match request {
            nsh_core::file_dialog::FileRequest::SaveDialog(dialog) => Some(dialog.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(dialogs.len(), 1);
    let dialog = &dialogs[0];
    assert_eq!(dialog.title.as_deref(), Some("Save"));
    assert_eq!(dialog.button_label.as_deref(), Some("Save"));
    assert_eq!(dialog.file_name.as_deref(), Some("Untitled.tex"));
    assert_eq!(dialog.filters.len(), 1);
    assert_eq!(dialog.filters[0].name, "LaTeX");
    assert_eq!(dialog.filters[0].extensions, vec!["tex"]);
    assert_eq!(fake.call_count(), 0);
    assert!(enabled(&app, "id:tex-save")?);
    Ok(())
}

#[test]
fn chinese_save_button_pending_cancel_saved_and_bound_copy_are_localized() -> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let mut app = start_chinese_with_save_port(Arc::new(fake.clone()))?;
    wait_text(&mut app, "id:note-home-new-latex", "新建 LaTeX 文档")?;
    new_tex(&mut app)?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 未命名 LaTeX");
    assert_eq!(text(&app, "id:tex-save"), "保存…");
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
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", "已取消保存；未写入文件。")?;
    assert!(
        seen.lock()
            .expect("observe")
            .iter()
            .any(|text| text == "等待选择保存位置…")
    );
    assert_eq!(fake.call_count(), 0);

    app.on_pick_save_path(Some(PathBuf::from("/tmp/zh-result.tex")))?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", "已保存到所选文件。")?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 zh-result.tex");
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(
        text(&app, "id:tex-save-reason"),
        "此文件已创建；本切片不提供后续保存。"
    );
    Ok(())
}

#[test]
fn active_save_blocks_tab_switch_new_close_and_window_until_worker_settles() -> Result<(), String> {
    let gate = Gate::new();
    let fake = ScriptedSavePort::new(vec![PortStep::Blocked {
        gate: gate.clone(),
        creation: created(),
    }]);
    let mut app = start_english_with_save_port(Arc::new(fake))?;
    go_home(&mut app)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    go_home(&mut app)?;
    app.press("id:note-home-new-latex")?;
    app.wait_for("id:tex-editor")?;
    paste(&mut app, "tex-body")?;
    app.on_pick_save_path(Some(PathBuf::from("/tmp/blocked.tex")))?;
    app.press("id:tex-save")?;
    app.wait_for("id:tex-save-running")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));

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
    assert!(present(&app, "id:note-tab-2")?);
    assert!(!present(&app, "id:note-close-prompt")?);

    gate.release();
    wait_text(&mut app, "id:tex-save-status", SAVED)?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(text(&app, "id:note-tab-2"), "#2 blocked.tex");
    Ok(())
}

#[test]
fn save_ticket_exhaustion_fails_before_dialog_or_port() -> Result<(), String> {
    let mut app = start_english_ticket(u64::MAX)?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-latex")?;
    app.wait_for("id:tex-editor")?;
    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-error",
        "The save could not be started; no file was written.",
    )?;
    assert!(app.screen().file_requests().is_empty());
    assert!(!present(&app, "id:tex-save-pending")?);
    assert!(enabled(&app, "id:tex-save")?);
    Ok(())
}

#[test]
fn saved_control_leaf_title_is_escaped_literal_and_survives_live_locale_switch()
-> Result<(), String> {
    let fake = ScriptedSavePort::new(vec![PortStep::Immediate(created())]);
    let tag = Arc::new(Mutex::new("ja".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let mut app = start_mutable_with_save_port(tag.clone(), calls, Arc::new(fake))?;
    wait_text(&mut app, "id:note-home-new-latex", "新しい LaTeX 文書")?;
    new_tex(&mut app)?;
    let path = PathBuf::from("/tmp/bad\u{202E}name.tex");
    app.on_pick_save_path(Some(path))?;
    app.press("id:tex-save")?;
    wait_text(
        &mut app,
        "id:tex-save-status",
        "選択したファイルに保存しました。",
    )?;
    let literal = "#1 bad\\u{202E}name.tex";
    assert_eq!(text(&app, "id:note-tab-1"), literal);
    assert!(!present(&app, "id:tex-source-badge")?);
    assert_eq!(text(&app, "id:tex-save-reason"), BOUND_JA);

    switch_locale(&tag, &mut app, "zh-CN")?;
    wait_text(
        &mut app,
        "id:tex-save-reason",
        "此文件已创建；本切片不提供后续保存。",
    )?;
    assert_eq!(text(&app, "id:note-tab-1"), literal);
    assert_eq!(text(&app, "id:note-tab-close-1"), format!("关闭 {literal}"));

    switch_locale(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:tex-save-reason", BOUND_JA)?;
    assert_eq!(text(&app, "id:note-tab-1"), literal);
    assert_eq!(
        text(&app, "id:note-tab-close-1"),
        "#1 bad\\u{202E}name.tex を閉じる"
    );
    Ok(())
}
