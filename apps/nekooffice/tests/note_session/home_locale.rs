use super::*;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_platform::system_locale::SystemLocalePort;
use nsh_core::ImageData;
use nsh_core::picker::PickedFile;
use nsh_testing::Headless;

const EN_HOME_NOTICE: &str = "Markdown source: create a tab, open a memory copy, or open a Markdown file from disk. Saving an opened disk file updates that file after a safety check; use Save a copy to create a new file.";
const JA_HOME_NOTICE: &str = "Markdown ソース：タブを作成するか、メモリコピーを開くか、ディスクから Markdown ファイルを開きます。ディスクから開いたファイルを保存すると、安全チェック後にそのファイルが更新されます。新しいファイルを作成するには「コピーを保存」を使用します。";
const JA_COPY_NOTICE: &str = "メモリコピーとしてのみ開きました。元のファイルは変更されません。保存すると新しいファイルに書き込まれ、元のファイルを上書きすることはありません。";
const EN_COPY_NOTICE: &str = "Opened as a memory copy only; the original file is not modified. Saving writes a new file and never overwrites the original.";
const JA_EDIT_REJECTED: &str =
    "編集が拒否されたため、ソースを最後に受け付けられたメモリ内テキストに戻しました。";
const EN_EDIT_REJECTED: &str =
    "Edit rejected; the source was restored to the last accepted memory text.";
const JA_NEW_FAILED: &str =
    "新しいメモリタブを開けませんでした。メモリ内の文書通し番号を使い切りました。";
const EN_NEW_FAILED: &str =
    "Could not open a new memory tab: the in-memory document sequence is exhausted.";
const JA_TEMPLATES_NOTICE: &str = "このスライスではテンプレートは接続されていません（保管庫やカタログはありません）。テンプレートページを表示している間も Markdown タブは開いたままで、ホームから作成または開いてください。";
const EN_TEMPLATES_NOTICE: &str = "Templates are not connected in this slice (no vault or catalog). Markdown tabs stay open while you visit Templates; create or open one from Home.";

fn picked(name: &str, bytes: &[u8]) -> PickedFile {
    PickedFile::new(name, "text/markdown", ImageData::new(bytes.to_vec()))
}

fn start_open(locale: Arc<dyn SystemLocalePort>) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe);
    let mut app = start_with_props_locale(props, locale)?;
    app.answer_picks_myself();
    Ok(app)
}

fn start_open_seed(locale: Arc<dyn SystemLocalePort>, documents: u64) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe).with_note_sequence_seed(documents, 0);
    let mut app = start_with_props_locale(props, locale)?;
    app.answer_picks_myself();
    Ok(app)
}

fn start_open_ticket(locale: Arc<dyn SystemLocalePort>, ticket: u64) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe).with_note_open_ticket_seed(ticket);
    let mut app = start_with_props_locale(props, locale)?;
    app.answer_picks_myself();
    Ok(app)
}

fn pick_error(app: &mut Headless, file: PickedFile, expected: &str) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![file])?;
    wait_text(app, "id:note-open-error", expected)?;
    assert!(!present(app, "id:note-tab-1")?);
    Ok(())
}

fn start_edit_refusal(locale: Arc<dyn SystemLocalePort>) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe).with_note_edit_refusal_probe();
    start_with_props_locale(props, locale)
}

fn mutable() -> (Arc<Mutex<String>>, Arc<AtomicUsize>) {
    (
        Arc::new(Mutex::new("en".to_owned())),
        Arc::new(AtomicUsize::new(0)),
    )
}

fn mutable_port(tag: &Arc<Mutex<String>>, calls: &Arc<AtomicUsize>) -> Arc<dyn SystemLocalePort> {
    Arc::new(MutableLocale {
        tag: Arc::clone(tag),
        calls: Arc::clone(calls),
    })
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

fn input_value(app: &Headless, selector: &str) -> String {
    app.screen()
        .input_field_text(selector)
        .expect("input field")
        .unwrap_or("")
        .to_owned()
}

fn acc_name(app: &Headless, selector: &str) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some(selector))?
        .ok_or_else(|| format!("missing {selector}"))?
        .name)
}

#[test]
fn english_home_editor_notices_and_default_title_are_byte_identical() -> Result<(), String> {
    let mut app = start_open(Arc::new(FixedEnglishLocale))?;
    app.wait_for("id:page-home")?;
    assert_eq!(view_text(&app, "id:note-home-notice"), EN_HOME_NOTICE);
    assert_eq!(
        view_text(&app, "id:note-home-open-file"),
        "Open Markdown file (memory only)…"
    );
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert_eq!(
        view_text(&app, "id:note-templates-notice"),
        EN_TEMPLATES_NOTICE
    );
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;

    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(acc_name(&app, "id:note-editor")?, "Markdown source");
    assert!(app.screen().matches("text:Type Markdown source…")?);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Memory source (not saved)"
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(
        acc_name(&app, "id:note-tab-close-1")?,
        "Close #1 Untitled MD"
    );

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    assert_eq!(
        view_text(&app, "id:note-open-pending"),
        "Waiting for a file selection…"
    );
    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "No file was selected; no tab was added.",
    )?;
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("notes.md", b"# Hi\n")])?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-open-copy-notice"), EN_COPY_NOTICE);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 notes.md");
    assert_eq!(view_text(&app, "id:note-doc-title"), "notes.md");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    Ok(())
}

#[test]
fn live_locale_switch_updates_home_editor_default_title_and_open_status() -> Result<(), String> {
    let (tag, calls) = mutable();
    let mut app = start_open(mutable_port(&tag, &calls))?;
    app.wait_for("id:page-home")?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-home-notice", JA_HOME_NOTICE)?;
    wait_text(
        &mut app,
        "id:note-home-open-file",
        "Markdown ファイルを開く（メモリのみ）…",
    )?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    wait_text(&mut app, "id:note-templates-notice", JA_TEMPLATES_NOTICE)?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;

    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 無題の MD");
    assert_eq!(view_text(&app, "id:note-doc-title"), "無題の MD");
    assert_eq!(
        acc_name(&app, "id:note-tab-close-1")?,
        "#1 無題の MD を閉じる"
    );
    assert_eq!(view_text(&app, "id:note-revision"), "リビジョン 0");
    assert_eq!(acc_name(&app, "id:note-editor")?, "Markdown ソース");
    assert!(app.screen().matches("text:Markdown ソースを入力…")?);
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "メモリ内ソース（未保存）"
    );
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "未保存の変更はありません（メモリ内のみ。保存されていません）"
    );

    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-tab-1", "#1 未命名 MD")?;
    wait_text(&mut app, "id:note-doc-title", "未命名 MD")?;
    wait_text(&mut app, "id:note-revision", "修订 0")?;
    wait_text(
        &mut app,
        "id:note-memory-source-title",
        "内存源码（未保存）",
    )?;
    assert_eq!(acc_name(&app, "id:note-editor")?, "Markdown 源码");
    assert_eq!(acc_name(&app, "id:note-tab-close-1")?, "关闭 #1 未命名 MD");

    switch_to(&tag, &mut app, "en")?;
    wait_text(&mut app, "id:note-tab-1", "#1 Untitled MD")?;
    wait_text(&mut app, "id:note-revision", "Revision 0")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MD");
    assert_eq!(
        acc_name(&app, "id:note-tab-close-1")?,
        "Close #1 Untitled MD"
    );

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    wait_text(&mut app, "id:note-home-notice", EN_HOME_NOTICE)?;
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:note-open-pending",
        "ファイルの選択を待っています…",
    )?;
    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "ファイルが選択されなかったため、タブは追加されませんでした。",
    )?;
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "未选择文件；未添加标签页。",
    )?;
    assert!(app.screen().enabled("id:note-home-open-file")?);

    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("bad.txt", b"x")])?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "所选文件不是 .md 或 .mdx 文件；未打开标签页。",
    )?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "選択したファイルは .md または .mdx ファイルではないため、タブを開きませんでした。",
    )?;
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    app.answer_pick(vec![picked("notes.md", b"body")])?;
    app.wait_for("id:note-editor")?;
    wait_text(&mut app, "id:note-open-copy-notice", JA_COPY_NOTICE)?;
    switch_to(&tag, &mut app, "en")?;
    wait_text(&mut app, "id:note-open-copy-notice", EN_COPY_NOTICE)?;
    assert_eq!(editor_text(&app), "body");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 notes.md");
    Ok(())
}

#[test]
fn note_new_failed_follows_live_locale() -> Result<(), String> {
    let (tag, calls) = mutable();
    let mut app = start_open_seed(mutable_port(&tag, &calls), u64::MAX)?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-new-failed")?;
    assert_eq!(view_text(&app, "id:note-new-failed"), EN_NEW_FAILED);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-new-failed", JA_NEW_FAILED)?;
    Ok(())
}

#[test]
fn edit_rejected_follows_live_locale() -> Result<(), String> {
    let (tag, calls) = mutable();
    let mut app = start_edit_refusal(mutable_port(&tag, &calls))?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    app.type_text("id:note-editor", "x")?;
    app.wait_for("id:note-edit-error")?;
    assert_eq!(view_text(&app, "id:note-edit-error"), EN_EDIT_REJECTED);
    assert_eq!(editor_text(&app), "");
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-edit-error", JA_EDIT_REJECTED)?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), "リビジョン 0");
    Ok(())
}

#[test]
fn rename_prefill_is_captured_at_open_and_cancel_restores_localized_default() -> Result<(), String>
{
    let (tag, calls) = mutable();
    let mut app = start_open(mutable_port(&tag, &calls))?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    assert_eq!(input_value(&app, "id:note-rename-input"), "Untitled MD");
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-revision", "リビジョン 0")?;
    assert_eq!(input_value(&app, "id:note-rename-input"), "Untitled MD");
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    wait_text(&mut app, "id:note-doc-title", "無題の MD")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 無題の MD");
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    assert_eq!(input_value(&app, "id:note-rename-input"), "無題の MD");
    app.press("id:note-rename-confirm")?;
    app.wait_for_gone("id:note-rename-input", Duration::from_secs(2))?;
    wait_text(&mut app, "id:note-doc-title", "無題の MD")?;
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-revision", "修订 0")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "無題の MD");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 無題の MD");
    Ok(())
}

#[test]
fn zh_tw_ko_es_home_editor_default_title_and_accessibility_copy() -> Result<(), String> {
    let cases = [
        (
            "zh-TW",
            "Markdown 原始碼：建立分頁、開啟記憶體副本，或從磁碟開啟 Markdown 檔案。儲存已開啟的磁碟檔案會在安全檢查後更新該檔案；使用「另存為副本」可建立新檔案。",
            "開啟 Markdown 檔案（僅記憶體）…",
            "本切片尚未連接範本（沒有保險庫或目錄）。造訪範本頁面時 Markdown 分頁會保持開啟；請從首頁新建或開啟一個。",
            "Markdown 原始碼",
            "輸入 Markdown 原始碼…",
            "修訂 0",
            "記憶體原始碼（未儲存）",
            "沒有未儲存的變更（僅在記憶體中；尚未儲存）",
            "未命名 MD",
            "關閉 #1 未命名 MD",
        ),
        (
            "ko",
            "Markdown 소스: 탭을 만들거나, 메모리 사본을 열거나, 디스크에서 Markdown 파일을 엽니다. 디스크에서 연 파일을 저장하면 안전 검사 후 해당 파일이 업데이트됩니다. 새 파일을 만들려면 사본 저장을 사용하세요.",
            "Markdown 파일 열기(메모리 전용)…",
            "이 슬라이스에서는 템플릿이 연결되지 않았습니다(보관함 또는 카탈로그 없음). 템플릿 페이지를 방문하는 동안 Markdown 탭은 열린 상태로 유지되며, Home에서 새로 만들거나 여세요.",
            "Markdown 소스",
            "Markdown 소스 입력…",
            "리비전 0",
            "메모리 소스(저장되지 않음)",
            "저장되지 않은 변경 사항 없음(메모리 전용, 저장되지 않음)",
            "제목 없는 MD",
            "#1 제목 없는 MD 닫기",
        ),
        (
            "es",
            "Código fuente de Markdown: crea una pestaña, abre una copia en memoria o abre un archivo de Markdown desde el disco. Guardar un archivo abierto desde el disco actualiza ese archivo tras una comprobación de seguridad; usa Guardar una copia para crear un archivo nuevo.",
            "Abrir archivo Markdown (solo en memoria)…",
            "Las plantillas no están conectadas en este fragmento (no hay bóveda ni catálogo). Las pestañas de Markdown siguen abiertas mientras visitas la página de plantillas; crea o abre una desde Inicio.",
            "Código fuente de Markdown",
            "Escribe código fuente de Markdown…",
            "Revisión 0",
            "Código fuente en memoria (sin guardar)",
            "Sin cambios sin guardar (solo en memoria; no guardado)",
            "MD sin título",
            "Cerrar #1 MD sin título",
        ),
    ];
    for (
        locale,
        home,
        open_label,
        templates,
        editor_label,
        placeholder,
        revision,
        source,
        clean,
        title,
        close_label,
    ) in cases
    {
        let mut app = start_open(Arc::new(FixedLocale(locale)))?;
        app.wait_for("id:page-home")?;
        wait_text(&mut app, "id:note-home-notice", home)?;
        wait_text(&mut app, "id:note-home-open-file", open_label)?;
        app.press("id:command-templates")?;
        app.wait_for("id:page-templates")?;
        wait_text(&mut app, "id:note-templates-notice", templates)?;
        app.press("id:command-home")?;
        app.wait_for("id:page-home")?;
        app.press("id:note-home-new-md")?;
        app.wait_for("id:note-editor")?;
        assert_eq!(
            view_text(&app, "id:note-tab-1"),
            format!("#1 {title}"),
            "{locale}"
        );
        assert_eq!(view_text(&app, "id:note-doc-title"), title, "{locale}");
        assert_eq!(
            acc_name(&app, "id:note-tab-close-1")?,
            close_label,
            "{locale}"
        );
        assert_eq!(acc_name(&app, "id:note-editor")?, editor_label, "{locale}");
        assert!(
            app.screen().matches(&format!("text:{placeholder}"))?,
            "{locale} placeholder"
        );
        assert_eq!(view_text(&app, "id:note-revision"), revision, "{locale}");
        assert_eq!(
            view_text(&app, "id:note-memory-source-title"),
            source,
            "{locale}"
        );
        assert_eq!(view_text(&app, "id:note-dirty-status"), clean, "{locale}");
    }
    Ok(())
}

#[test]
fn japanese_mdx_default_title_and_labels() -> Result<(), String> {
    let (tag, calls) = mutable();
    let mut app = start_open(mutable_port(&tag, &calls))?;
    app.wait_for("id:page-home")?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-home-notice", JA_HOME_NOTICE)?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-mdx")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 無題の MD");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 無題の MDX");
    assert_eq!(view_text(&app, "id:note-doc-title"), "無題の MDX");
    assert_eq!(
        acc_name(&app, "id:note-tab-close-2")?,
        "#2 無題の MDX を閉じる"
    );
    assert_eq!(view_text(&app, "id:note-revision"), "リビジョン 0");
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-tab-2", "#2 未命名 MDX")?;
    wait_text(&mut app, "id:note-doc-title", "未命名 MDX")?;
    assert_eq!(acc_name(&app, "id:note-tab-close-2")?, "关闭 #2 未命名 MDX");
    Ok(())
}

#[test]
fn ime_live_switch_updates_composing_status_tab_and_default_title() -> Result<(), String> {
    let (tag, calls) = mutable();
    let mut app = start_open(mutable_port(&tag, &calls))?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    app.compose("id:note-editor", "ni")?;
    wait_text(
        &mut app,
        "id:note-dirty-status",
        "Composition pending (preedit is not document text)",
    )?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD…");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:note-dirty-status",
        "変換入力中（未確定文字は文書テキストではありません）",
    )?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 無題の MD…");
    assert_eq!(view_text(&app, "id:note-revision"), "リビジョン 0");
    assert_eq!(editor_text(&app), "");
    switch_to(&tag, &mut app, "zh-TW")?;
    wait_text(
        &mut app,
        "id:note-dirty-status",
        "正在組合輸入（預編輯不計入文件文字）",
    )?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 未命名 MD…");
    assert_eq!(view_text(&app, "id:note-revision"), "修訂 0");
    assert_eq!(editor_text(&app), "");
    switch_to(&tag, &mut app, "ko")?;
    wait_text(
        &mut app,
        "id:note-dirty-status",
        "조합 입력 대기 중(프리편집은 문서 텍스트가 아님)",
    )?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 제목 없는 MD…");
    assert_eq!(view_text(&app, "id:note-revision"), "리비전 0");
    assert_eq!(editor_text(&app), "");
    app.compose("id:note-editor", "")?;
    wait_text(
        &mut app,
        "id:note-dirty-status",
        "저장되지 않은 변경 사항 없음(메모리 전용, 저장되지 않음)",
    )?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 제목 없는 MD");
    assert_eq!(editor_text(&app), "");
    Ok(())
}

#[test]
fn close_prompt_labels_and_accessible_follow_live_locale() -> Result<(), String> {
    let cases = [
        (
            "en",
            "Close #1 Untitled MD? Unsaved changes will be lost when this tab closes.",
            "Save (disabled)",
            "Save a copy…",
            "Discard",
            "Cancel",
        ),
        (
            "zh-CN",
            "关闭 #1 未命名 MD？此标签页关闭后未保存的更改将丢失。",
            "保存（不可用）",
            "另存为副本…",
            "放弃更改",
            "取消",
        ),
        (
            "zh-TW",
            "關閉 #1 未命名 MD？此分頁關閉後未儲存的變更將會遺失。",
            "儲存（無法使用）",
            "另存為副本…",
            "捨棄變更",
            "取消",
        ),
        (
            "ja",
            "#1 無題の MD を閉じますか？このタブを閉じると、未保存の変更は失われます。",
            "保存（使用不可）",
            "コピーを保存…",
            "変更を破棄",
            "キャンセル",
        ),
        (
            "ko",
            "#1 제목 없는 MD을(를) 닫을까요? 이 탭을 닫으면 저장되지 않은 변경 사항이 사라집니다.",
            "저장(사용 안 함)",
            "사본 저장…",
            "변경 사항 버리기",
            "취소",
        ),
        (
            "es",
            "¿Cerrar #1 MD sin título? Los cambios sin guardar se perderán al cerrar esta pestaña.",
            "Guardar (desactivado)",
            "Guardar una copia…",
            "Descartar",
            "Cancelar",
        ),
    ];
    let (tag, calls) = mutable();
    let mut app = start_open(mutable_port(&tag, &calls))?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    app.type_text("id:note-editor", "body")?;
    wait_text(
        &mut app,
        "id:note-dirty-status",
        "Unsaved changes — memory only, not saved",
    )?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    for (locale, title, save, copy, discard, cancel) in cases {
        if locale != "en" {
            switch_to(&tag, &mut app, locale)?;
            wait_text(&mut app, "id:note-close-prompt-title", title)?;
        }
        assert_eq!(view_text(&app, "id:note-close-prompt-title"), title);
        assert_eq!(view_text(&app, "id:note-close-prompt"), title);
        assert_eq!(acc_name(&app, "id:note-close-prompt")?, title);
        for (selector, expected) in [
            ("id:note-close-save", save),
            ("id:note-close-save-copy", copy),
            ("id:note-close-discard", discard),
            ("id:note-close-cancel", cancel),
        ] {
            assert_eq!(view_text(&app, selector), expected, "{locale} {selector}");
            assert_eq!(acc_name(&app, selector)?, expected, "{locale} {selector}");
        }
    }
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn memory_open_errors_cover_constructible_cases_and_live_switch() -> Result<(), String> {
    let too_large_en =
        "The selected file is larger than the 8 MiB memory-only limit; no tab was opened.";
    let too_large_ja =
        "選択したファイルはメモリのみの上限 8 MiB を超えているため、タブを開きませんでした。";
    let too_large_zh = "所选文件超过 8 MiB 的仅内存上限；未打开标签页。";
    let (tag, calls) = mutable();
    let mut app = start_open(mutable_port(&tag, &calls))?;
    pick_error(
        &mut app,
        PickedFile::too_large("big.md", "text/markdown", 8_388_609),
        too_large_en,
    )?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-open-error", too_large_ja)?;
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-open-error", too_large_zh)?;
    switch_to(&tag, &mut app, "en")?;
    wait_text(&mut app, "id:note-open-error", too_large_en)?;
    pick_error(
        &mut app,
        picked("file.txt", b"x"),
        "The selected file is not a .md or .mdx file; no tab was opened.",
    )?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "選択したファイルは .md または .mdx ファイルではないため、タブを開きませんでした。",
    )?;
    switch_to(&tag, &mut app, "en")?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "The selected file is not a .md or .mdx file; no tab was opened.",
    )?;
    pick_error(
        &mut app,
        picked("bad.md", b"\xFF\xFE"),
        "The selected file is not valid UTF-8 text; no tab was opened.",
    )?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "選択したファイルは有効な UTF-8 テキストではないため、タブを開きませんでした。",
    )?;
    switch_to(&tag, &mut app, "en")?;
    wait_text(
        &mut app,
        "id:note-open-error",
        "The selected file is not valid UTF-8 text; no tab was opened.",
    )?;
    pick_error(
        &mut app,
        picked("nul.md", b"a\0b"),
        "The selected file is not valid UTF-8 text; no tab was opened.",
    )?;

    let ticket_en = "Could not start the file selection because the in-memory ticket is exhausted; no tab was opened.";
    let (tag, calls) = mutable();
    let mut ticket = start_open_ticket(mutable_port(&tag, &calls), u64::MAX)?;
    ticket.wait_for("id:page-home")?;
    ticket.press("id:note-home-open-file")?;
    ticket.wait_for("id:note-open-error")?;
    assert_eq!(view_text(&ticket, "id:note-open-error"), ticket_en);
    assert!(ticket.pending_pick().is_none());
    switch_to(&tag, &mut ticket, "ja")?;
    wait_text(
        &mut ticket,
        "id:note-open-error",
        "メモリ内のチケットを使い切ったためファイル選択を開始できず、タブを開きませんでした。",
    )?;

    let sequence_en =
        "Could not open a new memory tab: the in-memory document sequence is exhausted.";
    let (tag, calls) = mutable();
    let mut sequence = start_open_seed(mutable_port(&tag, &calls), u64::MAX)?;
    sequence.wait_for("id:page-home")?;
    sequence.press("id:note-home-open-file")?;
    sequence.wait_for("id:note-open-pending")?;
    sequence.answer_pick(vec![picked("ok.md", b"body")])?;
    wait_text(&mut sequence, "id:note-open-error", sequence_en)?;
    switch_to(&tag, &mut sequence, "ja")?;
    wait_text(
        &mut sequence,
        "id:note-open-error",
        "新しいメモリタブを開けませんでした。メモリ内の文書通し番号を使い切りました。",
    )?;
    assert!(!present(&sequence, "id:note-tab-1")?);
    Ok(())
}
