use super::*;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};

use nekooffice_platform::SelectedFileWriteOutcome;

use crate::save_copy::{FakePort, Gate, PortStep, ReleaseOnDrop, VALID_PATH};

const EN_IME: &str = "Finish (Enter) or cancel (Esc) the input method composition first.";
const JA_IME: &str = "先に入力メソッドの変換を確定（Enter）またはキャンセル（Esc）してください。";
const ZH_IME: &str = "请先完成（Enter）或取消（Esc）输入法组合。";
const ZH_BUSY: &str = "另一个副本操作仍在完成中；未写入文件。";
const JA_BUSY: &str = "別のコピー操作がまだ完了していません。ファイルは書き込まれていません。";
const JA_PROMPT_SINGLE: &str = "コピーを選択した新しいファイルに保存しました。このタブには未保存の変更がまだあります。閉じるには「変更を破棄」、タブを残すには「キャンセル」を選んでください。";
const JA_PROMPT_WINDOW: &str = "コピーを選択した新しいファイルに保存しました。このタブには未保存の変更がまだあります。閉じる操作を続けるには「変更を破棄」、タブを残すには「キャンセル」を選んでください。";

fn mutable() -> (Arc<Mutex<String>>, Arc<AtomicUsize>) {
    (
        Arc::new(Mutex::new("en".to_owned())),
        Arc::new(AtomicUsize::new(0)),
    )
}

fn start_mutable(
    tag: &Arc<Mutex<String>>,
    calls: &Arc<AtomicUsize>,
    steps: Vec<PortStep>,
) -> Result<(Headless, FakePort), String> {
    let port = Arc::new(MutableLocale {
        tag: Arc::clone(tag),
        calls: Arc::clone(calls),
    });
    let fake = FakePort::new(steps);
    let selected: Arc<dyn nekooffice_platform::SelectedFilePort> = Arc::new(fake.clone());
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe).with_selected_file_port(selected);
    let app = start_with_props_locale(props, port)?;
    Ok((app, fake))
}

fn switch_to(tag: &Arc<Mutex<String>>, app: &mut Headless, locale: &str) -> Result<(), String> {
    *tag.lock().expect("locale tag") = locale.to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    Ok(())
}

fn save_to(app: &mut Headless, path: &str) -> Result<(), String> {
    app.on_pick_save_path(Some(PathBuf::from(path)))?;
    Ok(())
}

fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &nsh_core::PasteEvent::new(text))
}

#[test]
fn ime_blocks_copy_and_rename_with_localized_error_and_unchanged_state() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut app, false)?;
    app.compose("id:note-editor", "ni")?;
    assert!(!app.screen().enabled("id:note-undo")?);
    assert!(!app.screen().enabled("id:note-redo")?);
    let requests = app.screen().file_requests().len();
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-error")?;
    assert_eq!(view_text(&app, "id:note-save-copy-error"), EN_IME);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-save-copy-error", JA_IME)?;
    assert_eq!(view_text(&app, "id:note-revision"), "リビジョン 0");
    assert_eq!(fake.call_count(), 0);
    assert_eq!(app.screen().file_requests().len(), requests);
    app.compose("id:note-editor", "")?;
    wait_text(&mut app, "id:note-undo", "元に戻す")?;

    let (tag, calls) = mutable();
    let (mut rename, fake) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut rename, false)?;
    rename.press("id:note-rename")?;
    rename.wait_for("id:note-rename-input")?;
    rename.clear("id:note-rename-input")?;
    rename.paste(
        "id:note-rename-input",
        &nsh_core::PasteEvent::new("Pending"),
    )?;
    rename.compose("id:note-rename-input", "ni")?;
    assert!(!present(&rename, "id:note-undo")?);
    rename.press("id:note-rename-confirm")?;
    rename.wait_for("id:note-rename-error")?;
    assert_eq!(view_text(&rename, "id:note-rename-error"), EN_IME);
    switch_to(&tag, &mut rename, "zh-CN")?;
    wait_text(&mut rename, "id:note-rename-error", ZH_IME)?;
    assert_eq!(
        rename.screen().input_field_text("id:note-rename-input")?,
        Some("Pending")
    );
    assert!(!present(&rename, "id:note-doc-title")?);
    assert_eq!(view_text(&rename, "id:note-tab-1"), "#1 未命名 MD");
    assert_eq!(fake.call_count(), 0);
    rename.compose("id:note-rename-input", "")?;
    rename.press("id:note-rename-cancel")?;
    rename.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn prompt_keeps_controls_hidden_or_disabled_and_rename_form_hides_history() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, _) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(!present(&app, "id:note-save-copy")?);
    assert!(!present(&app, "id:note-rename")?);
    assert!(!app.screen().enabled("id:note-undo")?);
    assert!(!app.screen().enabled("id:note-redo")?);
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-close-save-copy", "另存为副本…")?;
    assert!(!present(&app, "id:note-save-copy")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    assert!(!present(&app, "id:note-undo")?);
    assert!(!present(&app, "id:note-redo")?);
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn lease_busy_active_path_switches_live_and_disabled_click_is_ignored() -> Result<(), String> {
    let gate = Gate::new();
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![
            PortStep::Blocked {
                gate: gate.clone(),
                outcome: SelectedFileWriteOutcome::Created,
            },
            PortStep::Immediate(SelectedFileWriteOutcome::Created),
        ],
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert!(!app.screen().enabled("id:note-save-copy")?);
    let requests = app.screen().file_requests().len();
    let _ = app.press("id:note-save-copy");
    assert_eq!(fake.call_count(), 1);
    assert!(!present(&app, "id:note-save-copy-error")?);
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-save-copy-running", "正在保存副本…")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert!(fake.calls()[0].cancel.is_cancelled());
    assert!(!present(&app, "id:note-save-copy-running")?);
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-error")?;
    wait_text(&mut app, "id:note-save-copy-error", ZH_BUSY)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), requests);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-save-copy-error", JA_BUSY)?;
    gate.release();
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-status")?;
    wait_text(
        &mut app,
        "id:note-save-copy-status",
        "コピーを選択した新しいファイルに保存しました。この文書と保存状態は変更されていません。",
    )?;
    assert_eq!(fake.call_count(), 2);
    Ok(())
}

#[test]
fn lease_busy_prompt_path_switches_live_and_prompt_stays() -> Result<(), String> {
    let gate = Gate::new();
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![
            PortStep::Blocked {
                gate: gate.clone(),
                outcome: SelectedFileWriteOutcome::Created,
            },
            PortStep::Immediate(SelectedFileWriteOutcome::Created),
        ],
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(fake.calls()[0].cancel.is_cancelled());
    let requests = app.screen().file_requests().len();
    switch_to(&tag, &mut app, "zh-CN")?;
    app.press("id:note-close-save-copy")?;
    app.wait_for("id:note-close-save-copy-error")?;
    wait_text(&mut app, "id:note-close-save-copy-error", ZH_BUSY)?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(fake.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), requests);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-close-save-copy-error", JA_BUSY)?;
    gate.release();
    app.press("id:note-close-save-copy")?;
    app.wait_for("id:note-close-save-copy-status")?;
    wait_text(&mut app, "id:note-close-save-copy-status", JA_PROMPT_SINGLE)?;
    assert_eq!(fake.call_count(), 2);
    Ok(())
}

#[test]
fn stale_prompt_feedback_does_not_leak_and_new_prompt_is_localized() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![
            PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
            PortStep::Immediate(SelectedFileWriteOutcome::Created),
        ],
    )?;
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?;
    paste(&mut app, "two")?;
    switch_to(&tag, &mut app, "zh-CN")?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    app.wait_for("id:note-close-save-copy-error")?;
    wait_text(
        &mut app,
        "id:note-close-save-copy-error",
        "所选文件已存在；未覆盖任何内容。",
    )?;
    app.press("id:note-close-discard")?;
    app.wait_for("id:note-close-prompt")?;
    for selector in [
        "id:note-close-save-copy-pending",
        "id:note-close-save-copy-running",
        "id:note-close-save-copy-status",
        "id:note-close-save-copy-error",
    ] {
        assert!(!present(&app, selector)?, "{selector} must not leak");
    }
    switch_to(&tag, &mut app, "ja")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    app.wait_for("id:note-close-save-copy-status")?;
    wait_text(&mut app, "id:note-close-save-copy-status", JA_PROMPT_WINDOW)?;
    assert_eq!(fake.call_count(), 2);
    Ok(())
}
