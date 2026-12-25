use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_core::PasteEvent;

fn start_fixed(locale: &'static str) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe);
    start_with_props_locale(props, Arc::new(FixedLocale(locale)))
}

fn start_mutable(tag: Arc<Mutex<String>>, calls: Arc<AtomicUsize>) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe);
    start_with_props_locale(props, Arc::new(MutableLocale { tag, calls }))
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

fn open_search(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    Ok(())
}

fn open_palette(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+shift+p")?;
    app.wait_for("id:command-palette")?;
    Ok(())
}

fn search_input(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-search-input")
        .expect("input")
        .unwrap_or("")
        .to_owned()
}

fn palette_input(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:command-palette-input")
        .expect("palette input")
        .unwrap_or("")
        .to_owned()
}

#[test]
fn english_search_and_palette_output_is_byte_identical() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_search(&mut app)?;
    assert_eq!(
        acc_name(&app, "id:note-search-overlay")?,
        "Search open Markdown tabs"
    );
    assert_eq!(
        acc_name(&app, "id:note-search-input")?,
        "Search open Markdown tabs"
    );
    assert!(app.screen().matches("text:Search open Markdown tabs")?);
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "No Markdown tabs are open."
    );
    assert!(!present(&app, "id:note-search-count")?);
    assert!(!present(&app, "id:note-search-no-results")?);
    assert_eq!(acc_name(&app, "id:note-search-close")?, "Close");
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    new_note(&mut app, false)?;
    app.paste("id:note-editor", &PasteEvent::new("needle one\nneedle two"))?;
    open_search(&mut app)?;
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "Type to search open Markdown tabs."
    );
    app.type_text("id:note-search-input", "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert_eq!(
        view_text(&app, "id:note-search-result-position-1"),
        "Line 1"
    );
    assert_eq!(
        acc_name(&app, "id:note-search-result-1")?,
        "#1 Untitled MD; Line 1; needle one needle two"
    );
    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "Untitled")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    assert_eq!(view_text(&app, "id:note-search-result-position-1"), "Title");
    assert_eq!(
        acc_name(&app, "id:note-search-result-1")?,
        "#1 Untitled MD; Title; Untitled MD"
    );
    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "zzz")?;
    assert_eq!(
        view_text(&app, "id:note-search-no-results"),
        "No matches in open Markdown tabs."
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    let body = format!("{} {}", "y".repeat(100), "x".repeat(120));
    app.paste("id:note-editor", &PasteEvent::new(body))?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "y")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "100 matches");
    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "x")?;
    assert_eq!(
        view_text(&app, "id:note-search-count"),
        "Showing first 100 of 120 matches."
    );
    assert!(present(&app, "id:note-search-result-100")?);
    assert!(!present(&app, "id:note-search-result-101")?);
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    open_palette(&mut app)?;
    assert_eq!(acc_name(&app, "id:command-palette")?, "Command palette");
    assert_eq!(
        acc_name(&app, "id:command-palette-input")?,
        "Type a command"
    );
    assert!(app.screen().matches("text:Type a command")?);
    assert_eq!(view_text(&app, "id:command-palette-close"), "Close");
    for (selector, expected) in [
        ("id:command-palette-item-note.new-md", "New Markdown (.md)"),
        ("id:command-palette-item-note.save", "Save"),
        ("id:command-palette-item-note.close-tab", "Close tab"),
        (
            "id:command-palette-item-note.search-tabs",
            "Search open Markdown tabs",
        ),
    ] {
        assert_eq!(acc_name(&app, selector)?, expected, "{selector}");
    }
    app.type_text("id:command-palette-input", "zzz")?;
    assert_eq!(
        view_text(&app, "id:command-palette-empty"),
        "No matching commands."
    );
    Ok(())
}

const ZH: [&str; 12] = [
    "搜索已打开的 Markdown 标签页",
    "没有打开的 Markdown 标签页。",
    "输入内容以搜索已打开的 Markdown 标签页。",
    "已打开的 Markdown 标签页中没有匹配项。",
    "1 个匹配",
    "2 个匹配",
    "共 120 个匹配，仅显示前 100 个。",
    "标题",
    "第 1 行",
    "#1 Untitled MD；第 1 行；needle one needle two",
    "关闭",
    "清除",
];

const JA: [&str; 12] = [
    "開いている Markdown タブを検索",
    "開いている Markdown タブはありません。",
    "入力して開いている Markdown タブを検索します。",
    "開いている Markdown タブに一致する項目はありません。",
    "1 件の一致",
    "2 件の一致",
    "一致する 120 件のうち、最初の 100 件を表示しています。",
    "タイトル",
    "1 行目",
    "#1 Untitled MD；1 行目；needle one needle two",
    "閉じる",
    "クリア",
];

fn localized_search_copy(locale: &'static str, copy: &[&str; 12]) -> Result<(), String> {
    let mut app = start_fixed(locale)?;
    app.wait_for("id:page-home")?;
    open_search(&mut app)?;
    assert_eq!(acc_name(&app, "id:note-search-overlay")?, copy[0]);
    assert_eq!(acc_name(&app, "id:note-search-input")?, copy[0]);
    assert!(app.screen().matches(&format!("text:{}", copy[0]))?);
    assert_eq!(view_text(&app, "id:note-search-empty"), copy[1]);
    assert!(!present(&app, "id:note-search-count")?);
    assert!(!present(&app, "id:note-search-no-results")?);
    assert_eq!(acc_name(&app, "id:note-search-close")?, copy[10]);
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    new_note(&mut app, false)?;
    open_search(&mut app)?;
    assert_eq!(view_text(&app, "id:note-search-empty"), copy[2]);
    app.type_text("id:note-search-input", "   ")?;
    assert_eq!(view_text(&app, "id:note-search-empty"), copy[2]);
    assert!(!present(&app, "id:note-search-clear")?);
    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "zzz")?;
    assert_eq!(view_text(&app, "id:note-search-no-results"), copy[3]);
    assert!(!present(&app, "id:note-search-count")?);
    assert!(!present(&app, "id:note-search-empty")?);
    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "Untitled")?;
    assert_eq!(view_text(&app, "id:note-search-count"), copy[4]);
    assert_eq!(view_text(&app, "id:note-search-result-position-1"), copy[7]);
    assert_eq!(
        acc_name(&app, "id:note-search-result-1")?,
        format!("#1 Untitled MD；{}；Untitled MD", copy[7])
    );
    app.clear("id:note-search-input")?;
    assert_eq!(view_text(&app, "id:note-search-empty"), copy[2]);
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    app.paste("id:note-editor", &PasteEvent::new("needle one\nneedle two"))?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), copy[5]);
    assert_eq!(view_text(&app, "id:note-search-result-position-1"), copy[8]);
    assert_eq!(acc_name(&app, "id:note-search-result-1")?, copy[9]);
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &PasteEvent::new("x".repeat(120)))?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "x")?;
    assert_eq!(view_text(&app, "id:note-search-count"), copy[6]);
    assert!(present(&app, "id:note-search-result-100")?);
    assert!(!present(&app, "id:note-search-result-101")?);
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    Ok(())
}

const ZH_PALETTE: [&str; 9] = [
    "命令面板",
    "输入命令",
    "关闭",
    "新建 Markdown（.md）",
    "保存",
    "关闭标签页",
    "搜索已打开的 Markdown 标签页",
    "没有匹配的命令。",
    "当前没有可用的命令。",
];

const JA_PALETTE: [&str; 9] = [
    "コマンドパレット",
    "コマンドを入力",
    "閉じる",
    "新しい Markdown（.md）",
    "保存",
    "タブを閉じる",
    "開いている Markdown タブを検索",
    "一致するコマンドはありません。",
    "現在使用できるコマンドはありません。",
];

fn localized_palette_copy(locale: &'static str, copy: &[&str; 9]) -> Result<(), String> {
    let mut app = start_fixed(locale)?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    open_palette(&mut app)?;
    assert_eq!(acc_name(&app, "id:command-palette")?, copy[0]);
    assert_eq!(acc_name(&app, "id:command-palette-input")?, copy[1]);
    assert!(app.screen().matches(&format!("text:{}", copy[1]))?);
    assert_eq!(view_text(&app, "id:command-palette-close"), copy[2]);
    let mut previous_y = f32::NEG_INFINITY;
    for (selector, expected) in [
        ("id:command-palette-item-note.new-md", copy[3]),
        ("id:command-palette-item-note.save", copy[4]),
        ("id:command-palette-item-note.close-tab", copy[5]),
        ("id:command-palette-item-note.search-tabs", copy[6]),
    ] {
        assert_eq!(acc_name(&app, selector)?, expected, "{selector}");
        assert!(
            app.screen().shows(expected),
            "{selector} visible {expected}"
        );
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing layout {selector}"))?;
        assert!(
            layout.bounds.origin.y.0 >= previous_y - 0.5,
            "{selector} out of order"
        );
        previous_y = layout.bounds.origin.y.0;
    }
    app.type_text("id:command-palette-input", "save")?;
    assert!(present(&app, "id:command-palette-item-note.save")?);
    assert_eq!(
        app.screen().active_descendant("id:command-palette-input")?,
        Some(app.screen().id("id:command-palette-item-note.save")?)
    );
    assert_eq!(
        acc_name(&app, "id:command-palette-item-note.save")?,
        copy[4]
    );
    app.clear("id:command-palette-input")?;
    app.type_text("id:command-palette-input", "zzz")?;
    assert_eq!(view_text(&app, "id:command-palette-empty"), copy[7]);
    app.clear("id:command-palette-input")?;
    app.type_text("id:command-palette-input", "new")?;
    app.press_key("enter")?;
    app.wait_for_gone("id:command-palette", Duration::from_secs(2))?;
    app.wait_for("id:note-tab-2")?;
    Ok(())
}

#[test]
fn zh_and_ja_search_empty_priorities_counts_positions_and_accessibility_are_localized()
-> Result<(), String> {
    localized_search_copy("zh-CN", &ZH)?;
    localized_search_copy("ja", &JA)
}

#[test]
fn zh_and_ja_palette_copy_filtering_order_and_execution_are_localized() -> Result<(), String> {
    localized_palette_copy("zh-CN", &ZH_PALETTE)?;
    localized_palette_copy("ja", &JA_PALETTE)
}

#[test]
fn live_locale_switch_preserves_search_and_palette_state() -> Result<(), String> {
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let mut app = start_mutable(Arc::clone(&tag), Arc::clone(&calls))?;
    app.wait_for("id:page-home")?;
    open_search(&mut app)?;
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "No Markdown tabs are open."
    );
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-search-empty", JA[1])?;
    switch_to(&tag, &mut app, "en")?;
    wait_text(
        &mut app,
        "id:note-search-empty",
        "No Markdown tabs are open.",
    )?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    new_note(&mut app, false)?;
    app.paste("id:note-editor", &PasteEvent::new("needle one\nneedle two"))?;
    let editor = editor_text(&app);
    let revision = view_text(&app, "id:note-revision");
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "Untitled")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-search-count", JA[4])?;
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-search-count", ZH[4])?;
    switch_to(&tag, &mut app, "en")?;
    wait_text(&mut app, "id:note-search-count", "1 match")?;
    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    let selected = app.screen().active_descendant("id:note-search-input")?;
    assert_eq!(selected, Some(app.screen().id("id:note-search-result-1")?));
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-search-count", "2 件の一致")?;
    assert_eq!(acc_name(&app, "id:note-search-overlay")?, JA[0]);
    assert_eq!(acc_name(&app, "id:note-search-input")?, JA[0]);
    assert_eq!(view_text(&app, "id:note-search-result-position-1"), JA[8]);
    assert_eq!(acc_name(&app, "id:note-search-result-1")?, JA[9]);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(editor_text(&app), editor);
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        selected
    );
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-search-count", "2 个匹配")?;
    assert_eq!(acc_name(&app, "id:note-search-overlay")?, ZH[0]);
    app.clear("id:note-search-input")?;
    wait_text(&mut app, "id:note-search-empty", ZH[2])?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-search-empty", JA[2])?;
    app.type_text("id:note-search-input", "zzz")?;
    wait_text(&mut app, "id:note-search-no-results", JA[3])?;
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-search-no-results", ZH[3])?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("q")?;
    assert_eq!(editor_text(&app), format!("{editor}q"));

    open_palette(&mut app)?;
    app.type_text("id:command-palette-input", "save")?;
    assert_eq!(palette_input(&app), "save");
    let selected = app.screen().active_descendant("id:command-palette-input")?;
    assert_eq!(
        selected,
        Some(app.screen().id("id:command-palette-item-note.save")?)
    );
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:command-palette-item-note.save", JA_PALETTE[4])?;
    assert_eq!(acc_name(&app, "id:command-palette")?, JA_PALETTE[0]);
    assert_eq!(acc_name(&app, "id:command-palette-input")?, JA_PALETTE[1]);
    assert_eq!(palette_input(&app), "save");
    assert_eq!(
        app.screen().active_descendant("id:command-palette-input")?,
        selected
    );
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:command-palette-item-note.save", ZH_PALETTE[4])?;
    app.clear("id:command-palette-input")?;
    app.type_text("id:command-palette-input", "zzz")?;
    wait_text(&mut app, "id:command-palette-empty", ZH_PALETTE[7])?;
    app.press_key("escape")?;
    app.wait_for_gone("id:command-palette", Duration::from_secs(2))?;
    app.press_key("y")?;
    assert_eq!(editor_text(&app), format!("{editor}qy"));
    assert!(calls.load(Ordering::SeqCst) >= 3);

    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &PasteEvent::new("x".repeat(120)))?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "x")?;
    assert_eq!(view_text(&app, "id:note-search-count"), ZH[6]);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-search-count", JA[6])?;
    switch_to(&tag, &mut app, "zh-CN")?;
    wait_text(&mut app, "id:note-search-count", ZH[6])?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn localized_guards_disabled_states_and_focus_are_unchanged() -> Result<(), String> {
    let mut app = start_fixed("ja")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &PasteEvent::new("needle body"))?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "n")?;
    assert_eq!(acc_name(&app, "id:note-search-clear")?, JA[11]);
    app.compose("id:note-search-input", "ni")?;
    assert!(!app.screen().enabled("id:note-search-clear")?);
    assert!(!app.screen().enabled("id:note-search-close")?);
    app.press_key("escape")?;
    assert!(present(&app, "id:note-search-overlay")?);
    app.compose("id:note-search-input", "")?;
    assert!(app.screen().enabled("id:note-search-clear")?);
    assert!(app.screen().enabled("id:note-search-close")?);
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("q")?;
    assert_eq!(editor_text(&app), "needle bodyq");

    let mut prompt = start_fixed("ja")?;
    prompt.wait_for("id:page-home")?;
    new_note(&mut prompt, false)?;
    prompt.paste("id:note-editor", &PasteEvent::new("draft"))?;
    prompt.press("id:note-tab-close-1")?;
    prompt.wait_for("id:note-close-prompt")?;
    prompt.press_key("mod+k")?;
    assert!(!present(&prompt, "id:note-search-overlay")?);
    prompt.press_key("mod+shift+p")?;
    assert!(!present(&prompt, "id:command-palette")?);
    assert!(present(&prompt, "id:note-close-prompt")?);
    prompt.press("id:note-close-cancel")?;
    prompt.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    open_palette(&mut prompt)?;
    prompt.compose("id:command-palette-input", "n")?;
    assert!(!prompt.screen().enabled("id:command-palette-close")?);
    assert_eq!(
        view_text(&prompt, "id:command-palette-close"),
        JA_PALETTE[2]
    );
    prompt.compose("id:command-palette-input", "")?;
    assert!(prompt.screen().enabled("id:command-palette-close")?);
    prompt.press_key("escape")?;
    prompt.wait_for_gone("id:command-palette", Duration::from_secs(2))?;
    prompt.press_key("z")?;
    assert_eq!(editor_text(&prompt), "draftz");
    Ok(())
}
