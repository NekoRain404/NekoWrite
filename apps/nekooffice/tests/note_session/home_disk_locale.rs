use super::*;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};

use nekooffice_app::AppProps;
use nekooffice_platform::SelectedFileReadOutcome;
use nekooffice_platform::system_locale::SystemLocalePort;
use nsh_testing::Headless;

use super::open_disk::{
    FakeExistingPort, FakePort, FakeReadPort, FakeReplacePort, Gate, ReadStep, choose_paths,
    fixture_snapshot, unique_dir,
};

const EN_DISK_NOTICE: &str = "Opened from the original file. Saving writes back to this file after a safety check; use Save a copy to create a new file.";
const JA_DISK_NOTICE: &str = "元のファイルから開きました。保存すると安全チェック後にこのファイルへ書き戻されます。新しいファイルを作成するには「コピーを保存」を使用します。";
const EN_DOCUMENT_SOURCE: &str = "Document source";
const JA_DOCUMENT_SOURCE: &str = "文書ソース";
const EN_READING: &str = "Reading the selected file…";
const JA_READING: &str = "選択したファイルを読み取っています…";

fn mutable() -> (Arc<Mutex<String>>, Arc<AtomicUsize>) {
    (
        Arc::new(Mutex::new("en".to_owned())),
        Arc::new(AtomicUsize::new(0)),
    )
}

fn start_disk_locale(
    locale: Arc<dyn SystemLocalePort>,
    read_steps: Vec<ReadStep>,
) -> Result<Headless, String> {
    let read = FakeReadPort::new(read_steps);
    let selected = FakePort::new(Vec::new());
    let existing = FakeExistingPort::new(Vec::new());
    let replace = FakeReplacePort::new(Vec::new());
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(Arc::new(selected))
        .with_existing_file_port(Arc::new(existing))
        .with_existing_file_replace_port(Arc::new(replace))
        .with_selected_file_read_port(Arc::new(read));
    start_with_props_locale(props, locale)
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

fn port(tag: &Arc<Mutex<String>>, calls: &Arc<AtomicUsize>) -> Arc<dyn SystemLocalePort> {
    Arc::new(MutableLocale {
        tag: Arc::clone(tag),
        calls: Arc::clone(calls),
    })
}

fn begin_disk_open(app: &mut Headless, path: &str) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    choose_paths(app, vec![path])?;
    app.press("id:note-home-open-disk-file")?;
    Ok(())
}

#[test]
fn disk_notice_document_source_and_reading_follow_live_locale() -> Result<(), String> {
    let dir = unique_dir();
    let (path, snapshot) = fixture_snapshot(&dir, "doc.md", b"disk body");
    let gate = Arc::new(Gate::new());
    let (tag, calls) = mutable();
    let mut app = start_disk_locale(
        port(&tag, &calls),
        vec![ReadStep::Blocked {
            gate: Arc::clone(&gate),
            outcome: SelectedFileReadOutcome::Read(snapshot),
        }],
    )?;
    begin_disk_open(&mut app, &path)?;
    app.wait_for("id:note-open-reading")?;
    assert_eq!(view_text(&app, "id:note-open-reading"), EN_READING);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-open-reading", JA_READING)?;
    gate.release();
    app.wait_for("id:note-open-disk-notice")?;
    wait_text(&mut app, "id:note-open-disk-notice", JA_DISK_NOTICE)?;
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        JA_DOCUMENT_SOURCE
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 doc.md");
    assert_eq!(editor_text(&app), "disk body");
    switch_to(&tag, &mut app, "en")?;
    wait_text(&mut app, "id:note-open-disk-notice", EN_DISK_NOTICE)?;
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        EN_DOCUMENT_SOURCE
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 doc.md");
    Ok(())
}

#[test]
fn disk_errors_follow_live_locale_without_opening_a_tab() -> Result<(), String> {
    let dir = unique_dir();
    let path = super::open_disk::fixture_file(&dir, "missing.md", b"x");
    let cases = [
        (
            SelectedFileReadOutcome::Missing,
            "The selected file no longer exists; no tab was opened.",
            "選択したファイルはもう存在しないため、タブを開きませんでした。",
            "所选文件已不存在；未打开标签页。",
        ),
        (
            SelectedFileReadOutcome::PermissionDenied,
            "The selected file could not be read: permission denied; no tab was opened.",
            "選択したファイルを読み取れませんでした（アクセス許可が拒否されました）。タブは開きませんでした。",
            "无法读取所选文件：权限被拒绝；未打开标签页。",
        ),
        (
            SelectedFileReadOutcome::Changed,
            "The selected file changed while it was being read; no tab was opened. Reopen it to try again.",
            "読み取り中に選択したファイルが変更されたため、タブを開きませんでした。もう一度開いて再試行してください。",
            "读取期间所选文件已更改；未打开标签页。请重新打开以重试。",
        ),
    ];
    for (outcome, en, ja, zh) in cases {
        let (tag, calls) = mutable();
        let mut app = start_disk_locale(port(&tag, &calls), vec![ReadStep::Immediate(outcome)])?;
        begin_disk_open(&mut app, &path)?;
        app.wait_for("id:note-open-error")?;
        assert_eq!(view_text(&app, "id:note-open-error"), en);
        switch_to(&tag, &mut app, "ja")?;
        wait_text(&mut app, "id:note-open-error", ja)?;
        assert!(!present(&app, "id:note-tab-1")?);
        switch_to(&tag, &mut app, "zh-CN")?;
        wait_text(&mut app, "id:note-open-error", zh)?;
        assert!(!present(&app, "id:note-tab-1")?);
        assert!(app.screen().enabled("id:note-home-open-disk-file")?);
    }
    Ok(())
}

#[test]
fn disk_cancel_follows_live_locale() -> Result<(), String> {
    let (tag, calls) = mutable();
    let mut app = start_disk_locale(port(&tag, &calls), Vec::new())?;
    app.wait_for("id:page-home")?;
    choose_paths(&mut app, Vec::new())?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-open-status")?;
    assert_eq!(
        view_text(&app, "id:note-open-status"),
        "No file was selected; no tab was added."
    );
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "ファイルが選択されなかったため、タブは追加されませんでした。",
    )?;
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}
