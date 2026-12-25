use super::*;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};

use nekooffice_platform::SelectedFileWriteOutcome;
use nekooffice_platform::system_locale::SystemLocalePort;
use nsh_core::MountItem;

use crate::save_copy::{FakePort, Gate, PortStep, ReleaseOnDrop, VALID_PATH};

const EN_RUNNING: &str = "Saving a copy…";
const ZH_RUNNING: &str = "正在保存副本…";
const JA_RUNNING: &str = "コピーを保存しています…";
const ZH_ACTION: &str = "将副本另存到新文件…";
const JA_ACTION: &str = "コピーを新しいファイルに保存…";
const ES_ACTION: &str = "Guardar una copia en un archivo nuevo…";
const EN_PATH_INVALID: &str =
    "The selected path cannot be used as a new file; no file was written.";
const ZH_PATH_INVALID: &str = "所选路径不能用作新文件；未写入文件。";
const JA_PATH_INVALID: &str =
    "選択したパスは新しいファイルとして使用できません。ファイルは書き込まれていません。";
const ES_PATH_INVALID: &str =
    "La ruta seleccionada no se puede usar como archivo nuevo; no se escribió ningún archivo.";
const EN_EXTENSION: &str = "The selected file name must end in .md or .mdx; no file was written.";
const ZH_EXTENSION: &str = "所选文件名必须以 .md 或 .mdx 结尾；未写入文件。";
const JA_EXTENSION: &str =
    "選択したファイル名は .md または .mdx で終わる必要があります。ファイルは書き込まれていません。";
const ES_EXTENSION: &str = "El nombre del archivo seleccionado debe terminar en .md o .mdx; no se escribió ningún archivo.";
const EN_DIALOG: &str = "The save dialog is unavailable; no file was written.";
const ZH_DIALOG: &str = "保存对话框不可用；未写入文件。";
const JA_DIALOG: &str = "保存ダイアログを使用できません。ファイルは書き込まれていません。";
const ES_DIALOG: &str = "El diálogo de guardado no está disponible; no se escribió ningún archivo.";
const EN_TOO_LARGE: &str = "The note is larger than the 8 MiB copy limit; no file was written.";
const ZH_TOO_LARGE: &str = "笔记超过 8 MiB 的副本上限；未写入文件。";
const JA_TOO_LARGE: &str =
    "ノートが 8 MiB のコピー上限を超えています。ファイルは書き込まれていません。";
const ES_TOO_LARGE: &str =
    "La nota supera el límite de copia de 8 MiB; no se escribió ningún archivo.";
const JA_SAVED: &str =
    "コピーを選択した新しいファイルに保存しました。この文書と保存状態は変更されていません。";
const ES_SAVED: &str = "Se guardó una copia en el archivo nuevo seleccionado. Este documento y su estado de guardado no cambiaron.";
const ZH_EXISTS: &str = "所选文件已存在；未覆盖任何内容。";
const JA_EXISTS: &str = "選択したファイルはすでに存在します。何も上書きされていません。";
const ES_EXISTS: &str = "El archivo seleccionado ya existe; no se sobrescribió nada.";
const JA_PENDING: &str = "新しいファイルのパスを待っています…";
const ZH_CANCELLED: &str = "已取消保存副本；未写入文件。";
const JA_CANCELLED: &str = "コピーの保存をキャンセルしました。ファイルは書き込まれていません。";
const ZH_PROMPT_SINGLE: &str = "已将副本保存到所选新文件。此标签页仍有未保存的更改；请选择“放弃更改”以关闭，或选择“取消”以保留。";
const JA_PROMPT_SINGLE: &str = "コピーを選択した新しいファイルに保存しました。このタブには未保存の変更がまだあります。閉じるには「変更を破棄」、タブを残すには「キャンセル」を選んでください。";
const JA_PROMPT_WINDOW: &str = "コピーを選択した新しいファイルに保存しました。このタブには未保存の変更がまだあります。閉じる操作を続けるには「変更を破棄」、タブを残すには「キャンセル」を選んでください。";
const ZH_TICKET: &str = "无法开始保存副本，因为内存票据已耗尽；未写入文件。";
const JA_TICKET: &str = "メモリ内のチケットを使い切ったため、コピーの保存を開始できませんでした。ファイルは書き込まれていません。";

fn mutable() -> (Arc<Mutex<String>>, Arc<AtomicUsize>) {
    (
        Arc::new(Mutex::new("en".to_owned())),
        Arc::new(AtomicUsize::new(0)),
    )
}

fn start_with_port(
    port: Arc<dyn SystemLocalePort>,
    fake: FakePort,
    ticket_seed: Option<u64>,
) -> Result<(Headless, FakePort), String> {
    let selected: Arc<dyn nekooffice_platform::SelectedFilePort> = Arc::new(fake.clone());
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let mut props = AppProps::new(StartupPlan::empty(), probe).with_selected_file_port(selected);
    if let Some(seed) = ticket_seed {
        props = props.with_note_open_ticket_seed(seed);
    }
    let app = start_with_props_locale(props, port)?;
    Ok((app, fake))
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
    start_with_port(port, FakePort::new(steps), None)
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

fn acc_name(app: &Headless, selector: &str) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some(selector))?
        .ok_or_else(|| format!("missing {selector}"))?
        .name)
}

fn save_to(app: &mut Headless, path: &str) -> Result<(), String> {
    app.on_pick_save_path(Some(PathBuf::from(path)))?;
    Ok(())
}

fn paste_draft(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &nsh_core::PasteEvent::new(text))
}

#[test]
fn rename_undo_redo_labels_and_errors_switch_live_without_state_change() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, _) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut app, false)?;
    paste_draft(&mut app, "one")?;
    assert_eq!(view_text(&app, "id:note-undo"), "Undo");
    assert_eq!(view_text(&app, "id:note-redo"), "Redo");
    assert_eq!(view_text(&app, "id:note-rename"), "Rename…");
    assert_eq!(
        view_text(&app, "id:note-save-copy"),
        "Save a copy to a new file…"
    );

    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    assert_eq!(acc_name(&app, "id:note-rename-input")?, "Document title");
    assert_eq!(view_text(&app, "id:note-rename-confirm"), "Save title");
    assert_eq!(view_text(&app, "id:note-rename-cancel"), "Cancel");
    app.clear("id:note-rename-input")?;
    app.press("id:note-rename-confirm")?;
    wait_text(
        &mut app,
        "id:note-rename-error",
        "Enter a title; the title was not changed.",
    )?;
    let revision = view_text(&app, "id:note-revision");
    let input = app
        .screen()
        .input_field_text("id:note-rename-input")?
        .unwrap_or("")
        .to_owned();
    for (locale, action, input_label, confirm, cancel, error) in [
        (
            "zh-CN",
            "重命名…",
            "文档标题",
            "保存标题",
            "取消",
            "请输入标题；标题未更改。",
        ),
        (
            "ja",
            "名前を変更…",
            "文書タイトル",
            "タイトルを保存",
            "キャンセル",
            "タイトルを入力してください。タイトルは変更されていません。",
        ),
        (
            "es",
            "Renombrar…",
            "Título del documento",
            "Guardar título",
            "Cancelar",
            "Introduce un título; el título no cambió.",
        ),
    ] {
        switch_to(&tag, &mut app, locale)?;
        wait_text(&mut app, "id:note-rename-error", error)?;
        assert_eq!(acc_name(&app, "id:note-rename-input")?, input_label);
        assert_eq!(view_text(&app, "id:note-rename-confirm"), confirm);
        assert_eq!(view_text(&app, "id:note-rename-cancel"), cancel);
        assert_eq!(
            view_text(&app, "id:note-revision"),
            if locale == "zh-CN" {
                "修订 1"
            } else if locale == "ja" {
                "リビジョン 1"
            } else {
                "Revisión 1"
            }
        );
        assert!(present(&app, "id:note-tab-1")?);
        assert_eq!(
            app.screen().input_field_text("id:note-rename-input")?,
            Some(input.as_str())
        );
        assert_eq!(acc_name(&app, "id:note-rename-confirm")?, confirm);
        let _ = action;
    }
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    wait_text(&mut app, "id:note-rename", "Renombrar…")?;
    assert_eq!(view_text(&app, "id:note-undo"), "Deshacer");
    assert_eq!(view_text(&app, "id:note-redo"), "Rehacer");
    for (locale, action, undo, redo) in [
        ("zh-CN", "重命名…", "撤销", "重做"),
        ("ja", "名前を変更…", "元に戻す", "やり直す"),
        ("es", "Renombrar…", "Deshacer", "Rehacer"),
    ] {
        switch_to(&tag, &mut app, locale)?;
        wait_text(&mut app, "id:note-rename", action)?;
        assert_eq!(view_text(&app, "id:note-undo"), undo);
        assert_eq!(view_text(&app, "id:note-redo"), redo);
    }
    app.press("id:note-undo")?;
    wait_text(&mut app, "id:note-undo", "Deshacer")?;
    assert_eq!(view_text(&app, "id:note-revision"), "Revisión 2");
    app.press("id:note-redo")?;
    assert_eq!(view_text(&app, "id:note-revision"), "Revisión 3");
    assert_eq!(revision, "Revision 1");
    Ok(())
}

#[test]
fn save_copy_running_status_and_error_switch_live_and_keep_tab_state() -> Result<(), String> {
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
            PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
        ],
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste_draft(&mut app, "draft")?;
    let revision = view_text(&app, "id:note-revision");
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-running")?;
    assert_eq!(view_text(&app, "id:note-save-copy-running"), EN_RUNNING);
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(fake.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), 1);
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-save-copy-running", ZH_RUNNING)?;
    assert_eq!(view_text(&app, "id:note-save-copy"), ZH_ACTION);
    assert_eq!(acc_name(&app, "id:note-save-copy")?, ZH_ACTION);
    // Running phase, active context and the in-flight ticket survive the switch.
    assert!(present(&app, "id:note-save-copy-running")?);
    assert_eq!(fake.call_count(), 1);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-save-copy-running", JA_RUNNING)?;
    assert_eq!(view_text(&app, "id:note-save-copy"), JA_ACTION);
    assert_eq!(acc_name(&app, "id:note-save-copy")?, JA_ACTION);
    assert!(present(&app, "id:note-save-copy-running")?);
    assert_eq!(fake.call_count(), 1);
    gate.release();
    app.wait_for("id:note-save-copy-status")?;
    wait_text(&mut app, "id:note-save-copy-status", JA_SAVED)?;
    assert_eq!(view_text(&app, "id:note-revision"), "リビジョン 1");
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "未保存の変更があります — メモリ内のみで、保存されていません"
    );
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    switch_to(&tag, &mut app, "es")?;
    wait_text(&mut app, "id:note-save-copy-status", ES_SAVED)?;
    assert_eq!(view_text(&app, "id:note-save-copy"), ES_ACTION);
    assert_eq!(acc_name(&app, "id:note-save-copy")?, ES_ACTION);
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-error")?;
    wait_text(&mut app, "id:note-save-copy-error", ES_EXISTS)?;
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-save-copy-error", ZH_EXISTS)?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-save-copy-error", JA_EXISTS)?;
    assert_eq!(view_text(&app, "id:note-revision"), "リビジョン 1");
    assert_eq!(view_text(&app, "id:note-save"), "Save…");
    let _ = revision;
    Ok(())
}

fn observe_texts(app: &mut Headless) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    app.observe(move |_step, batch| {
        for item in &batch.items {
            if let MountItem::Text { text, .. } = item {
                sink.lock().expect("observe").push(text.text.to_string());
            }
        }
    });
    seen
}

#[test]
fn pending_non_english_initial_render_is_captured_via_observe() -> Result<(), String> {
    for (locale, pending, cancelled) in [
        ("ja", JA_PENDING, JA_CANCELLED),
        ("zh-CN", "等待选择新文件路径…", ZH_CANCELLED),
    ] {
        let port: Arc<dyn SystemLocalePort> = Arc::new(FixedLocale(locale));
        let (mut app, _) = start_with_port(port, FakePort::new(Vec::new()), None)?;
        new_note(&mut app, false)?;
        save_to(&mut app, VALID_PATH)?;
        app.on_pick_save_path(None)?;
        let seen = observe_texts(&mut app);
        app.press("id:note-save-copy")?;
        wait_text(&mut app, "id:note-save-copy-status", cancelled)?;
        assert!(
            seen.lock()
                .expect("seen")
                .iter()
                .any(|text| text.contains(pending)),
            "{locale} pending text not observed"
        );
        let port: Arc<dyn SystemLocalePort> = Arc::new(FixedLocale(locale));
        let (mut prompt, _) = start_with_port(port, FakePort::new(Vec::new()), None)?;
        new_note(&mut prompt, false)?;
        paste_draft(&mut prompt, "draft")?;
        prompt.press("id:note-tab-close-1")?;
        prompt.wait_for("id:note-close-prompt")?;
        prompt.on_pick_save_path(None)?;
        let seen = observe_texts(&mut prompt);
        prompt.press("id:note-close-save-copy")?;
        wait_text(&mut prompt, "id:note-close-save-copy-status", cancelled)?;
        assert!(
            seen.lock()
                .expect("seen")
                .iter()
                .any(|text| text.contains(pending)),
            "{locale} prompt pending text not observed"
        );
    }
    Ok(())
}

#[test]
fn close_prompt_copy_running_and_single_window_status_switch_live() -> Result<(), String> {
    let gate = Gate::new();
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(
        &tag,
        &calls,
        vec![PortStep::Blocked {
            gate: gate.clone(),
            outcome: SelectedFileWriteOutcome::Created,
        }],
    )?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut app, false)?;
    paste_draft(&mut app, "draft")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-close-save-copy")?;
    app.wait_for("id:note-close-save-copy-running")?;
    assert_eq!(
        view_text(&app, "id:note-close-save-copy-running"),
        EN_RUNNING
    );
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(fake.call_count(), 1);
    let requests = app.screen().file_requests().len();
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-close-save-copy-running", ZH_RUNNING)?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert!(view_text(&app, "id:note-close-prompt-title").contains("#1"));
    // Prompt context/target, running phase and ticket survive the switch.
    assert_eq!(fake.call_count(), 1);
    assert_eq!(app.screen().file_requests().len(), requests);
    gate.release();
    app.wait_for("id:note-close-save-copy-status")?;
    wait_text(&mut app, "id:note-close-save-copy-status", ZH_PROMPT_SINGLE)?;
    assert!(present(&app, "id:note-close-prompt")?);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-close-save-copy-status", JA_PROMPT_SINGLE)?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 無題の MD •");
    assert_eq!(fake.call_count(), 1);
    // Cancelling after the switches answers the original prompt token for tab #1.
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 無題の MD •");
    let _ = calls;

    let (tag, calls) = mutable();
    let (mut window, _) = start_mutable(
        &tag,
        &calls,
        vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)],
    )?;
    new_note(&mut window, false)?;
    paste_draft(&mut window, "draft")?;
    window.press_window_close("main")?;
    window.wait_for("id:note-close-prompt")?;
    save_to(&mut window, VALID_PATH)?;
    window.press("id:note-close-save-copy")?;
    window.wait_for("id:note-close-save-copy-status")?;
    assert_eq!(
        view_text(&window, "id:note-close-save-copy-status"),
        "A copy was saved to the selected new file. This tab still has unsaved changes; choose Discard to continue closing or Cancel to keep it."
    );
    switch_to(&tag, &mut window, "ja")?;
    wait_text(
        &mut window,
        "id:note-close-save-copy-status",
        JA_PROMPT_WINDOW,
    )?;
    Ok(())
}

#[test]
fn ticket_exhaustion_switches_live_with_zero_requests() -> Result<(), String> {
    let (tag, calls) = mutable();
    let port = Arc::new(MutableLocale {
        tag: Arc::clone(&tag),
        calls: Arc::clone(&calls),
    });
    let (mut app, fake) = start_with_port(port, FakePort::new(Vec::new()), Some(u64::MAX))?;
    new_note(&mut app, false)?;
    save_to(&mut app, VALID_PATH)?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-error")?;
    assert_eq!(
        view_text(&app, "id:note-save-copy-error"),
        "Could not start saving a copy because the in-memory ticket is exhausted; no file was written."
    );
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-save-copy-error", ZH_TICKET)?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-save-copy-error", JA_TICKET)?;
    assert_eq!(fake.call_count(), 0);
    assert!(app.screen().file_requests().is_empty());
    Ok(())
}

#[test]
fn localized_error_paths_for_invalid_extension_dialog_and_size() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, fake) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut app, false)?;
    save_to(&mut app, "relative.md")?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-error")?;
    assert_eq!(view_text(&app, "id:note-save-copy-error"), EN_PATH_INVALID);
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-save-copy-error", ZH_PATH_INVALID)?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-save-copy-error", JA_PATH_INVALID)?;
    switch_to(&tag, &mut app, "es")?;
    wait_text(&mut app, "id:note-save-copy-error", ES_PATH_INVALID)?;

    save_to(&mut app, "/tmp/a.txt")?;
    app.press("id:note-save-copy")?;
    app.wait_for("id:note-save-copy-error")?;
    wait_text(&mut app, "id:note-save-copy-error", ES_EXTENSION)?;
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-save-copy-error", ZH_EXTENSION)?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-save-copy-error", JA_EXTENSION)?;
    assert_eq!(fake.call_count(), 0);

    let (tag, calls) = mutable();
    let (mut unavailable, _) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut unavailable, false)?;
    unavailable.press("id:note-save-copy")?;
    unavailable.wait_for("id:note-save-copy-error")?;
    assert_eq!(
        view_text(&unavailable, "id:note-save-copy-error"),
        EN_DIALOG
    );
    switch_to(&tag, &mut unavailable, "zh-CN")?;
    wait_text(&mut unavailable, "id:note-save-copy-error", ZH_DIALOG)?;
    switch_to(&tag, &mut unavailable, "ja")?;
    wait_text(&mut unavailable, "id:note-save-copy-error", JA_DIALOG)?;
    switch_to(&tag, &mut unavailable, "es")?;
    wait_text(&mut unavailable, "id:note-save-copy-error", ES_DIALOG)?;

    let (tag, calls) = mutable();
    let (mut huge, fake) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut huge, false)?;
    paste_draft(&mut huge, &"a".repeat(8_388_609))?;
    save_to(&mut huge, VALID_PATH)?;
    huge.press("id:note-save-copy")?;
    huge.wait_for("id:note-save-copy-error")?;
    assert_eq!(view_text(&huge, "id:note-save-copy-error"), EN_TOO_LARGE);
    switch_to(&tag, &mut huge, "zh-CN")?;
    wait_text(&mut huge, "id:note-save-copy-error", ZH_TOO_LARGE)?;
    switch_to(&tag, &mut huge, "ja")?;
    wait_text(&mut huge, "id:note-save-copy-error", JA_TOO_LARGE)?;
    switch_to(&tag, &mut huge, "es")?;
    wait_text(&mut huge, "id:note-save-copy-error", ES_TOO_LARGE)?;
    assert_eq!(fake.call_count(), 0);
    let _ = EN_EXTENSION;
    Ok(())
}

#[test]
fn live_switch_preserves_focus_on_rename_input_and_editor() -> Result<(), String> {
    let (tag, calls) = mutable();
    let (mut app, _) = start_mutable(&tag, &calls, Vec::new())?;
    new_note(&mut app, false)?;
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    app.clear("id:note-rename-input")?;
    app.paste("id:note-rename-input", &nsh_core::PasteEvent::new("Focus"))?;
    for (locale, key, expected) in [
        ("zh-CN", "x", "Focusx"),
        ("ja", "y", "Focusxy"),
        ("es", "z", "Focusxyz"),
    ] {
        switch_to(&tag, &mut app, locale)?;
        app.press_key(key)?;
        assert_eq!(
            app.screen().input_field_text("id:note-rename-input")?,
            Some(expected),
            "rename input keeps focus across {locale}"
        );
    }
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("Base"))?;
    for (locale, key, expected) in [
        ("zh-CN", "a", "Basea"),
        ("ja", "b", "Baseab"),
        ("es", "c", "Baseabc"),
    ] {
        switch_to(&tag, &mut app, locale)?;
        app.press_key(key)?;
        assert_eq!(
            app.screen().input_field_text("id:note-editor")?,
            Some(expected),
            "editor keeps focus across {locale}"
        );
    }
    Ok(())
}
