use super::*;
use crate::note::{NoteFilePorts, NoteKind, NoteSeed, NoteUi};
use crate::route::HOME_ROUTE_ID;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
use crate::startup_migration::{
    unavailable_existing_file_port as existing, unavailable_selected_file_port as selected,
    unavailable_selected_file_read_port as read,
};
use nekooffice_docs::Page;
use nekooffice_localization::{
    Catalog, CatalogSet, LanguageTag, LocalePreference, MessageId, RawMessage,
    builtin::builtin_catalogs,
};
use nsh_core::element::Root;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

fn make_note_with_panel(panel: Signal<bool>) -> NoteUi {
    NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        panel,
        NoteFilePorts::new(selected(), existing(), read()),
        signal(None),
        signal(HOME_ROUTE_ID),
    )
}

fn snapshot(locale: &str) -> LocaleSnapshot {
    let resolved = builtin_catalogs()
        .unwrap()
        .resolve(&LanguageTag::parse(locale).unwrap())
        .unwrap();
    LocaleSnapshot::from_resolved(
        LocaleGeneration::initial(),
        LocalePreference::System,
        resolved,
    )
}

fn missing_snapshot(omit_close: bool) -> LocaleSnapshot {
    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical() && !(omit_close && *id == MessageId::Close))
        .map(|id| {
            let text = if id.argument_names().is_empty() {
                "x".to_owned()
            } else {
                id.argument_names()
                    .iter()
                    .map(|name| format!("{{{name}}}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            RawMessage::plain(id, Box::leak(text.into_boxed_str()))
        })
        .collect();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale.clone(), 1, &entries).unwrap()])
        .unwrap();
    let resolved = set.resolve_system_candidates(&[locale]).unwrap();
    LocaleSnapshot::from_resolved(
        LocaleGeneration::initial(),
        LocalePreference::System,
        resolved,
    )
}

fn stale_locale_window() -> impl IntoElement {
    let panel = signal(false);
    let mut note = make_note_with_panel(panel);
    let locale = signal(snapshot("en"));
    note.locale_snapshot = locale;
    note.new_note(NoteKind::Md);
    note.open_palette_shortcut();
    note.palette_query_changed("tab");
    note.session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    note.sync();
    note.activate_palette_submit();
    let ja = snapshot("ja");
    let zh = snapshot("zh-CN");
    let missing = missing_snapshot(true);
    nsh_core::element::desktop::window()
        .id("palette-locale-stale")
        .title("Palette locale stale probe")
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            crate::note::bind_window(note, &win);
            let ja = ja.clone();
            let zh = zh.clone();
            let missing = missing.clone();
            bind_key("f1", locale, ja);
            bind_key("f2", locale, zh);
            bind_key("f3", locale, missing);
            bind_key("f4", panel, true);
            view().test_id("palette-locale-stale-root").child(when(
                move || note.palette_open.get(),
                move || command_palette(note),
            ))
        })
}

#[component]
fn StaleLocaleProbe() -> impl IntoElement {
    stale_locale_window()
}

fn missing_locale_window() -> impl IntoElement {
    let panel = signal(false);
    let note = make_note_with_panel(panel);
    note.locale_snapshot.set(missing_snapshot(true));
    note.new_note(NoteKind::Md);
    note.open_palette_shortcut();
    nsh_core::element::desktop::window()
        .id("palette-locale-missing")
        .title("Palette locale missing probe")
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            crate::note::bind_window(note, &win);
            bind_missing_home_key("f2", note, panel);
            view()
                .test_id("palette-locale-missing-root")
                .child(
                    text(move || {
                        format!("{}|{}", note.view.get().tabs.len(), note.palette_open.get())
                    })
                    .test_id("palette-locale-missing-state"),
                )
                .child(when(
                    move || note.palette_open.get(),
                    move || command_palette(note),
                ))
        })
}

#[component]
fn MissingLocaleProbe() -> impl IntoElement {
    missing_locale_window()
}

fn start_probe<C: nsh_core::element::Component>(selector: &str) -> Result<Headless, String>
where
    C::Props: Default,
{
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<C>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for(selector)?;
    Ok(app)
}

fn acc_name(app: &Headless, selector: &str) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some(selector))?
        .ok_or_else(|| format!("missing {selector}"))?
        .name)
}

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if view_text(app, selector) == expected {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} == {expected:?}; got {:?}",
                view_text(app, selector)
            ));
        }
        app.next_change(std::time::Duration::from_millis(20))?;
    }
}

fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}

fn palette_input(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:command-palette-input")
        .expect("palette input")
        .unwrap_or("")
        .to_owned()
}

fn bind_missing_home_key(key: &'static str, note: NoteUi, panel: Signal<bool>) {
    nsh_core::element::on_key_with(
        key,
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| {
            panel.set(true);
            note.session
                .with(|session| session.show_page(Page::Home))
                .expect("home");
            note.sync();
        },
    );
}

fn bind_key<T: Clone + 'static>(key: &'static str, signal: Signal<T>, value: T) {
    nsh_core::element::on_key_with(
        key,
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| signal.set(value.clone()),
    );
}

#[test]
fn stale_notice_switches_locale_live_without_changing_palette_state() -> Result<(), String> {
    let mut app = start_probe::<StaleLocaleProbe>("id:command-palette-notice")?;
    app.wait_for("id:command-palette-notice")?;
    assert_eq!(
        view_text(&app, "id:command-palette-notice"),
        "That command is not available now."
    );
    assert_eq!(palette_input(&app), "tab");
    assert_eq!(
        acc_name(&app, "id:command-palette-input")?,
        "Type a command"
    );
    assert_eq!(
        app.screen().active_descendant("id:command-palette-input")?,
        Some(
            app.screen()
                .id("id:command-palette-item-note.search-tabs")?
        )
    );

    app.press_key("f1")?;
    wait_text(
        &mut app,
        "id:command-palette-notice",
        "そのコマンドは現在使用できません。",
    )?;
    assert_eq!(
        acc_name(&app, "id:command-palette-input")?,
        "コマンドを入力"
    );
    assert_eq!(palette_input(&app), "tab");
    app.press_key("f2")?;
    wait_text(&mut app, "id:command-palette-notice", "该命令当前不可用。")?;
    assert_eq!(
        app.screen().active_descendant("id:command-palette-input")?,
        Some(
            app.screen()
                .id("id:command-palette-item-note.search-tabs")?
        )
    );
    app.press_key("f4")?;
    wait_text(&mut app, "id:command-palette-empty", "当前没有可用的命令。")?;
    app.press_key("f1")?;
    wait_text(
        &mut app,
        "id:command-palette-empty",
        "現在使用できるコマンドはありません。",
    )?;
    app.press_key("f3")?;
    wait_text(&mut app, "id:command-palette-notice", "[unavailable]")?;
    assert_eq!(acc_name(&app, "id:command-palette-close")?, "[unavailable]");
    assert!(app.screen().enabled("id:command-palette-close")?);
    wait_text(&mut app, "id:command-palette-empty", "[unavailable]")?;
    wait_text(&mut app, "id:command-palette-notice", "[unavailable]")?;
    Ok(())
}

#[test]
fn missing_catalog_palette_keeps_canonical_filter_execute_and_close() -> Result<(), String> {
    let mut app = start_probe::<MissingLocaleProbe>("id:command-palette")?;
    assert_eq!(acc_name(&app, "id:command-palette")?, "[unavailable]");
    assert_eq!(acc_name(&app, "id:command-palette-input")?, "[unavailable]");
    assert_eq!(view_text(&app, "id:command-palette-close"), "[unavailable]");
    assert!(app.screen().enabled("id:command-palette-close")?);
    assert!(app.screen().matches("text:[unavailable]")?);
    for selector in [
        "id:command-palette-item-note.new-md",
        "id:command-palette-item-note.save",
        "id:command-palette-item-note.close-tab",
        "id:command-palette-item-note.search-tabs",
    ] {
        assert!(present(&app, selector)?, "{selector}");
        assert_eq!(acc_name(&app, selector)?, "[unavailable]", "{selector}");
    }
    app.compose("id:command-palette-input", "n")?;
    assert!(!app.screen().enabled("id:command-palette-close")?);
    assert_eq!(view_text(&app, "id:command-palette-close"), "[unavailable]");
    app.compose("id:command-palette-input", "")?;
    assert!(app.screen().enabled("id:command-palette-close")?);
    app.type_text("id:command-palette-input", "zzz")?;
    app.wait_for("id:command-palette-empty")?;
    assert_eq!(view_text(&app, "id:command-palette-empty"), "[unavailable]");
    app.clear("id:command-palette-input")?;
    app.type_text("id:command-palette-input", "new")?;
    assert!(present(&app, "id:command-palette-item-note.new-md")?);
    assert_eq!(
        app.screen().active_descendant("id:command-palette-input")?,
        Some(app.screen().id("id:command-palette-item-note.new-md")?)
    );
    app.press_key("enter")?;
    wait_text(&mut app, "id:palette-locale-missing-state", "2|false")?;
    app.wait_for_gone("id:command-palette", std::time::Duration::from_secs(2))?;
    app.press_key("mod+shift+p")?;
    app.wait_for("id:command-palette")?;
    app.press_key("f2")?;
    app.wait_for("id:command-palette-empty")?;
    assert_eq!(view_text(&app, "id:command-palette-empty"), "[unavailable]");
    assert!(!present(&app, "id:command-palette-item-note.new-md")?);
    assert!(app.screen().enabled("id:command-palette-close")?);
    app.press("id:command-palette-close")?;
    app.wait_for_gone("id:command-palette", std::time::Duration::from_secs(2))?;
    Ok(())
}
