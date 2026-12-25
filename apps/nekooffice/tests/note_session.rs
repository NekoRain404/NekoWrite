//! NKO-101/103 in-memory Markdown source notes: pure session transitions plus
//! headless `app_root` behavior over the real Main window path.

#![cfg(target_os = "linux")]

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "note_session/actions_guards.rs"]
mod actions_guards;
#[path = "note_session/actions_layout.rs"]
mod actions_layout;
#[path = "note_session/actions_locale.rs"]
mod actions_locale;
#[path = "note_session/basic.rs"]
mod basic;
#[path = "note_session/close.rs"]
mod close;
#[path = "note_session/close_prompt_copy.rs"]
mod close_prompt_copy;
#[path = "note_session/close_prompt_escape.rs"]
mod close_prompt_escape;
#[path = "note_session/close_prompt_locale.rs"]
mod close_prompt_locale;
#[path = "note_session/command_palette.rs"]
mod command_palette;
#[path = "note_session/history_fixture.rs"]
mod history_fixture;
#[path = "note_session/home_disk_locale.rs"]
mod home_disk_locale;
#[path = "note_session/home_layout.rs"]
mod home_layout;
#[path = "note_session/home_locale.rs"]
mod home_locale;
#[path = "note_session/new_shortcut.rs"]
mod new_shortcut;
#[path = "note_session/open.rs"]
mod open;
#[path = "note_session/open_disk.rs"]
mod open_disk;
#[path = "note_session/overlay_layout.rs"]
mod overlay_layout;
#[path = "note_session/overlay_locale.rs"]
mod overlay_locale;
#[path = "note_session/pure.rs"]
mod pure;
#[path = "note_session/regression.rs"]
mod regression;
#[path = "note_session/rename.rs"]
mod rename;
#[path = "note_session/save_copy.rs"]
mod save_copy;
#[path = "note_session/save_existing.rs"]
mod save_existing;
#[path = "note_session/save_history.rs"]
mod save_history;
#[path = "note_session/save_history_localization.rs"]
mod save_history_localization;
#[path = "note_session/save_localization.rs"]
mod save_localization;
#[path = "note_session/save_new.rs"]
mod save_new;
#[path = "note_session/search.rs"]
mod search;
#[path = "note_session/tab_close_shortcut.rs"]
mod tab_close_shortcut;
#[path = "note_session/tab_cycle.rs"]
mod tab_cycle;
#[path = "note_session/trash.rs"]
mod trash;
#[path = "note_session/undo_redo.rs"]
mod undo_redo;
#[path = "note_session/window.rs"]
mod window;

pub(crate) struct FixedEnglishLocale;

impl SystemLocalePort for FixedEnglishLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse("en").expect("tag"),
        ])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct FixedLocale(&'static str);

impl SystemLocalePort for FixedLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse(self.0).expect("tag"),
        ])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct MutableLocale {
    tag: Arc<Mutex<String>>,
    calls: Arc<AtomicUsize>,
}

impl SystemLocalePort for MutableLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let tag = self.tag.lock().expect("locale tag").clone();
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse(&tag).expect("tag"),
        ])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

fn start_with_props(props: AppProps) -> Result<Headless, String> {
    start_with_props_locale(props, Arc::new(FixedEnglishLocale))
}

fn start_with_props_locale(
    props: AppProps,
    locale: Arc<dyn SystemLocalePort>,
) -> Result<Headless, String> {
    let props = props
        .with_system_locale_port(locale)
        .with_default_history_access(crate::history_fixture::fake_history());
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

fn start_headless() -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    start_with_props(AppProps::new(StartupPlan::empty(), probe))
}

fn start_with_note_seed(documents: u64, displays: u64) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props =
        AppProps::new(StartupPlan::empty(), probe).with_note_sequence_seed(documents, displays);
    start_with_props(props)
}

fn start_with_edit_refusal() -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe).with_note_edit_refusal_probe();
    start_with_props(props)
}

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}

fn editor_text(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-editor")
        .expect("one editor input")
        .unwrap_or("")
        .to_owned()
}

fn memory_source(app: &Headless) -> String {
    view_text(app, "id:note-memory-source")
}

fn has_text(app: &Headless, text: &str) -> bool {
    app.screen().texts().contains(&text)
}

fn wait_until(
    app: &mut Headless,
    mut condition: impl FnMut(&Headless) -> bool,
    what: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if condition(app) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {what}; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected:?}"),
    )
}

fn new_note(app: &mut Headless, mdx: bool) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    if mdx {
        app.press("id:note-home-new-mdx")?;
    } else {
        app.press("id:note-home-new-md")?;
    }
    app.wait_for("id:note-editor")?;
    Ok(())
}

const JA_STATUS: [&str; 6] = [
    "未保存の変更はありません（メモリ内のみ。保存されていません）",
    "未保存の変更があります — メモリ内のみで、保存されていません",
    "未保存の変更はありません（ファイルに保存済み）。",
    "未保存の変更があります — ファイルに保存されていません。",
    "変換入力中（未確定文字は文書テキストではありません）",
    "保存結果が未確認のため、保存と閉じる操作はブロックされています。",
];

const ZH_STATUS: [&str; 6] = [
    "没有未保存的更改（仅在内存中；未保存）",
    "未保存的更改——仅在内存中，未保存到文件",
    "没有未保存的更改（已保存到文件）。",
    "未保存的更改——尚未保存到文件。",
    "正在组合输入（预编辑不计入文档文本）",
    "保存结果未确认——保存和关闭已阻止。",
];

fn start_localized_save(
    locale: &'static str,
    steps: Vec<save_copy::PortStep>,
) -> Result<(Headless, save_copy::FakePort), String> {
    use nekooffice_platform::SelectedFilePort;

    let fake = save_copy::FakePort::new(steps);
    let selected: Arc<dyn SelectedFilePort> = Arc::new(fake.clone());
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe).with_selected_file_port(selected);
    let app = start_with_props_locale(props, Arc::new(FixedLocale(locale)))?;
    Ok((app, fake))
}

fn assert_localized_six_statuses(locale: &'static str, copies: &[&str; 6]) -> Result<(), String> {
    use nekooffice_platform::SelectedFileWriteOutcome;

    // clean / dirty / composing (memory-only tab)
    let (mut clean, _) = start_localized_save(locale, Vec::new())?;
    new_note(&mut clean, false)?;
    wait_text(&mut clean, "id:note-dirty-status", copies[0])?;

    let (mut dirty, _) = start_localized_save(locale, Vec::new())?;
    new_note(&mut dirty, false)?;
    dirty.paste("id:note-editor", &nsh_core::PasteEvent::new("draft"))?;
    wait_text(&mut dirty, "id:note-dirty-status", copies[1])?;

    let (mut composing, _) = start_localized_save(locale, Vec::new())?;
    new_note(&mut composing, false)?;
    composing.compose("id:note-editor", "ni")?;
    wait_text(&mut composing, "id:note-dirty-status", copies[4])?;
    composing.compose("id:note-editor", "")?;

    // clean_saved / dirty_saved (bound tab via the existing Save fixture)
    let (mut clean_saved, _) = start_localized_save(
        locale,
        vec![save_copy::PortStep::Immediate(
            SelectedFileWriteOutcome::Created,
        )],
    )?;
    new_note(&mut clean_saved, false)?;
    save_new::save_path(&mut clean_saved, save_new::VALID_PATH)?;
    clean_saved.press("id:note-save")?;
    wait_text(&mut clean_saved, "id:note-dirty-status", copies[2])?;

    let (mut dirty_saved, _) = start_localized_save(
        locale,
        vec![save_copy::PortStep::Immediate(
            SelectedFileWriteOutcome::Created,
        )],
    )?;
    new_note(&mut dirty_saved, false)?;
    save_new::save_path(&mut dirty_saved, save_new::VALID_PATH)?;
    dirty_saved.press("id:note-save")?;
    wait_text(&mut dirty_saved, "id:note-dirty-status", copies[2])?;
    dirty_saved.paste("id:note-editor", &nsh_core::PasteEvent::new("changed"))?;
    wait_text(&mut dirty_saved, "id:note-dirty-status", copies[3])?;

    // reconciling (existing unconfirmed save fixture)
    let (mut reconcile, _) = start_localized_save(
        locale,
        vec![save_copy::PortStep::Immediate(
            SelectedFileWriteOutcome::Unconfirmed,
        )],
    )?;
    new_note(&mut reconcile, false)?;
    save_new::save_path(&mut reconcile, save_new::VALID_PATH)?;
    reconcile.press("id:note-save")?;
    wait_text(&mut reconcile, "id:note-dirty-status", copies[5])?;
    Ok(())
}

#[test]
fn all_six_dirty_statuses_render_in_japanese_and_chinese() -> Result<(), String> {
    assert_localized_six_statuses("ja", &JA_STATUS)?;
    assert_localized_six_statuses("zh-CN", &ZH_STATUS)
}

#[test]
fn foreground_locale_reread_during_composition_keeps_preedit_body_and_revision()
-> Result<(), String> {
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let port = MutableLocale {
        tag: Arc::clone(&tag),
        calls: Arc::clone(&calls),
    };
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe);
    let mut app = start_with_props_locale(props, Arc::new(port))?;
    new_note(&mut app, false)?;
    app.compose("id:note-editor", "ni")?;
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "Composition pending (preedit is not document text)"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    *tag.lock().expect("locale tag") = "ja".to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    wait_text(
        &mut app,
        "id:note-dirty-status",
        "変換入力中（未確定文字は文書テキストではありません）",
    )?;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    // Headless exposes no direct focus/scroll getter. Observable equivalents:
    // the preedit is still pending (only explicit cancel ends it), the body and
    // revision are untouched, and the tab chip keeps its composing suffix.
    assert_eq!(editor_text(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), "リビジョン 0");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 無題の MD…");
    app.compose("id:note-editor", "")?;
    wait_text(
        &mut app,
        "id:note-dirty-status",
        "未保存の変更はありません（メモリ内のみ。保存されていません）",
    )?;
    assert_eq!(editor_text(&app), "");
    assert_eq!(view_text(&app, "id:note-revision"), "リビジョン 0");
    Ok(())
}
