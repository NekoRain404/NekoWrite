use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nekooffice_app::startup_migration::app_root;
use nekooffice_platform::system_locale::SystemLocalePort;
use nsh_core::PasteEvent;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

const JA_TAB: &str = "#1 Untitled MD を閉じますか？このタブを閉じると、未保存の変更は失われます。";
const JA_WINDOW: &str = "#1 Untitled MD に未保存の変更があります。ウィンドウを閉じますか？";
const JA_SAVE: &str = "保存（使用不可）";
const JA_COPY: &str = "コピーを保存…";
const JA_DISCARD: &str = "変更を破棄";
const JA_CANCEL: &str = "キャンセル";

fn start_sized(locale: Arc<dyn SystemLocalePort>, width: f32) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_system_locale_port(locale)
        .with_default_history_access(crate::history_fixture::fake_history());
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(640.0)),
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

fn start_lang(locale: &'static str, width: f32) -> Result<Headless, String> {
    start_sized(Arc::new(FixedLocale(locale)), width)
}

fn mutable_locale() -> (Arc<Mutex<String>>, Arc<AtomicUsize>) {
    (
        Arc::new(Mutex::new("en".to_owned())),
        Arc::new(AtomicUsize::new(0)),
    )
}

fn start_mutable(tag: Arc<Mutex<String>>, calls: Arc<AtomicUsize>) -> Result<Headless, String> {
    start_sized(Arc::new(MutableLocale { tag, calls }), 960.0)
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

fn open_dirty_prompt(app: &mut Headless, body: &str) -> Result<(), String> {
    new_note(app, false)?;
    app.paste("id:note-editor", &PasteEvent::new(body))?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    Ok(())
}

fn assert_prompt_labels(
    app: &Headless,
    title: &str,
    save: &str,
    copy: &str,
    discard: &str,
    cancel: &str,
) -> Result<(), String> {
    assert_eq!(view_text(app, "id:note-close-prompt"), title);
    assert_eq!(view_text(app, "id:note-close-prompt-title"), title);
    assert_eq!(acc_name(app, "id:note-close-prompt")?, title);
    for (selector, expected) in [
        ("id:note-close-save", save),
        ("id:note-close-save-copy", copy),
        ("id:note-close-discard", discard),
        ("id:note-close-cancel", cancel),
    ] {
        assert_eq!(view_text(app, selector), expected, "{selector}");
        assert_eq!(acc_name(app, selector)?, expected, "{selector}");
    }
    Ok(())
}

fn assert_button_order(app: &Headless) -> Result<(), String> {
    let selectors = [
        "id:note-close-save",
        "id:note-close-save-copy",
        "id:note-close-discard",
        "id:note-close-cancel",
    ];
    let mut previous: Option<(f32, f32)> = None;
    for selector in selectors {
        let origin = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing layout {selector}"))?
            .bounds
            .origin;
        let now = (origin.x.0, origin.y.0);
        if let Some(prev) = previous {
            let same_row = (prev.1 - now.1).abs() < 0.5;
            let in_order = if same_row {
                now.0 > prev.0
            } else {
                now.1 > prev.1
            };
            assert!(
                in_order,
                "{selector} out of order: prev={prev:?} now={now:?}"
            );
        }
        previous = Some(now);
    }
    Ok(())
}

#[test]
fn english_close_prompt_baseline_selectors_labels_and_disabled_state_are_preserved()
-> Result<(), String> {
    let mut app = start_headless()?;
    open_dirty_prompt(&mut app, "body")?;
    assert_prompt_labels(
        &app,
        "Close #1 Untitled MD? Unsaved changes will be lost when this tab closes.",
        "Save (disabled)",
        "Save a copy…",
        "Discard",
        "Cancel",
    )?;
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert!(app.screen().enabled("id:note-close-save-copy")?);
    assert!(app.screen().enabled("id:note-close-discard")?);
    assert!(app.screen().enabled("id:note-close-cancel")?);
    assert_button_order(&app)?;
    Ok(())
}

#[test]
fn prompt_open_live_switch_updates_tab_prompt_labels_and_accessibility_without_state_change()
-> Result<(), String> {
    let (tag, calls) = mutable_locale();
    let mut app = start_mutable(Arc::clone(&tag), Arc::clone(&calls))?;
    open_dirty_prompt(&mut app, "body")?;
    let revision = view_text(&app, "id:note-revision");
    let tab = view_text(&app, "id:note-tab-1");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-close-prompt-title", JA_TAB)?;
    wait_text(&mut app, "id:note-close-cancel", JA_CANCEL)?;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_prompt_labels(&app, JA_TAB, JA_SAVE, JA_COPY, JA_DISCARD, JA_CANCEL)?;
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert!(app.screen().enabled("id:note-close-save-copy")?);
    assert!(app.screen().enabled("id:note-close-discard")?);
    assert!(app.screen().enabled("id:note-close-cancel")?);
    assert_button_order(&app)?;
    assert_eq!(editor_text(&app), "body");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "未保存の変更があります — メモリ内のみで、保存されていません"
    );
    assert_eq!(view_text(&app, "id:note-tab-1"), tab);
    app.press("id:note-close-discard")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    Ok(())
}

#[test]
fn window_prompt_live_switch_keeps_token_target_sequence_and_cancel_path() -> Result<(), String> {
    let (tag, calls) = mutable_locale();
    let mut app = start_mutable(Arc::clone(&tag), Arc::clone(&calls))?;
    open_dirty_prompt(&mut app, "one")?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, true)?;
    app.paste("id:note-editor", &PasteEvent::new("two"))?;
    app.press_window_close("main")?;
    app.wait_for("id:note-close-prompt")?;
    assert_eq!(
        view_text(&app, "id:note-close-prompt-title"),
        "Close window with unsaved changes in #1 Untitled MD?"
    );
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-close-prompt-title", JA_WINDOW)?;
    assert_eq!(view_text(&app, "id:note-close-prompt"), JA_WINDOW);
    assert_eq!(acc_name(&app, "id:note-close-prompt")?, JA_WINDOW);
    app.press("id:note-close-discard")?;
    app.wait_for("id:note-close-prompt")?;
    wait_text(
        &mut app,
        "id:note-close-prompt-title",
        "#2 Untitled MDX に未保存の変更があります。ウィンドウを閉じますか？",
    )?;
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "Untitled MDX");
    assert_eq!(editor_text(&app), "two");
    Ok(())
}

#[test]
fn prompt_open_then_composition_then_locale_switch_preserves_preedit_body_and_revision()
-> Result<(), String> {
    let (tag, calls) = mutable_locale();
    let mut app = start_mutable(Arc::clone(&tag), Arc::clone(&calls))?;
    open_dirty_prompt(&mut app, "base")?;
    let revision = view_text(&app, "id:note-revision");
    app.compose("id:note-editor", "ni")?;
    let composing = "未保存の変更があります — メモリ内のみで、保存されていません";
    assert!(!view_text(&app, "id:note-dirty-status").is_empty());
    assert_ne!(view_text(&app, "id:note-dirty-status"), composing);
    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:note-close-prompt-title", JA_TAB)?;
    wait_text(
        &mut app,
        "id:note-dirty-status",
        "変換入力中（未確定文字は文書テキストではありません）",
    )?;
    assert!(present(&app, "id:note-close-prompt")?);
    assert_eq!(editor_text(&app), "base");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    app.compose("id:note-editor", "")?;
    wait_text(&mut app, "id:note-dirty-status", composing)?;
    assert_eq!(editor_text(&app), "base");
    assert_eq!(view_text(&app, "id:note-revision"), revision);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn renamed_title_with_braces_and_bidi_is_interpolated_once_in_prompt() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    app.paste("id:note-editor", &PasteEvent::new("body"))?;
    app.press("id:note-rename")?;
    app.wait_for("id:note-rename-input")?;
    app.clear("id:note-rename-input")?;
    app.paste(
        "id:note-rename-input",
        &PasteEvent::new("x {display} {title} \u{202e}"),
    )?;
    app.press("id:note-rename-confirm")?;
    app.wait_for("id:note-editor")?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    let expected = "Close #1 x {display} {title} \\u{202E}? Unsaved changes will be lost when this tab closes.";
    assert_eq!(view_text(&app, "id:note-close-prompt"), expected);
    assert_eq!(view_text(&app, "id:note-close-prompt-title"), expected);
    assert_eq!(acc_name(&app, "id:note-close-prompt")?, expected);
    Ok(())
}

fn assert_layout(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("missing layout {selector}"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} hidden/clipped: {layout:?}"
    );
    let b = layout.bounds;
    assert!(
        b.origin.x.0 >= -0.5
            && b.origin.y.0 >= -0.5
            && b.origin.x.0 + b.size.width.0 <= width + 0.5
            && b.origin.y.0 + b.size.height.0 <= 640.5,
        "{selector} outside viewport {width}x640: {b:?}"
    );
    Ok(())
}

#[test]
fn six_language_prompts_fit_and_wrap_without_clipping_at_420_and_960() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        for width in [420.0_f32, 960.0] {
            let mut app = start_lang(locale, width)?;
            open_dirty_prompt(&mut app, "body")?;
            for selector in [
                "id:note-close-prompt",
                "id:note-close-prompt-title",
                "id:note-close-save",
                "id:note-close-save-copy",
                "id:note-close-discard",
                "id:note-close-cancel",
            ] {
                assert_layout(&app, selector, width)?;
            }
            assert_button_order(&app)?;
        }
    }
    Ok(())
}
