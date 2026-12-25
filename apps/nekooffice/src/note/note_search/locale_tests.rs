use super::state::{position_message, result_accessible_message};
use super::*;
use crate::note::{NoteFilePorts, NoteKind, NoteSeed, NoteSession, NoteUi};
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
use crate::startup_migration::{
    unavailable_existing_file_port as existing, unavailable_selected_file_port as selected,
    unavailable_selected_file_read_port as read,
};
use nekooffice_localization::{
    Catalog, CatalogSet, LanguageTag, LocalePreference, MessageId, RawMessage,
};
use nsh_core::element::Root;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

fn make_note() -> NoteUi {
    NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        NoteFilePorts::new(selected(), existing(), read()),
        signal(None),
        signal(HOME_ROUTE_ID),
    )
}

fn open_note(note: &NoteUi, body: &str) {
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("note");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, body))
        .expect("edit");
    note.sync();
}

fn snapshot_with_entries(entries: Vec<RawMessage>) -> LocaleSnapshot {
    let locale = LanguageTag::parse("en").unwrap();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale.clone(), 1, &entries).unwrap()])
        .unwrap();
    let resolved = set.resolve_system_candidates(&[locale]).unwrap();
    LocaleSnapshot::from_resolved(
        LocaleGeneration::initial(),
        LocalePreference::System,
        resolved,
    )
}

fn critical_entries(omit_close: bool) -> Vec<RawMessage> {
    MessageId::ALL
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
        .collect()
}

fn missing_search_window(locale: LocaleSnapshot) -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(locale);
    open_note(
        &note,
        &format!("needle one\nneedle two\n{}", "x".repeat(120)),
    );
    note.open_search();
    note.search_query_changed("needle");
    nsh_core::element::desktop::window()
        .id("search-locale-missing")
        .title("Search locale missing probe")
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            crate::note::bind_window(note, &win);
            let editor_note = note;
            view()
                .test_id("search-locale-missing-root")
                .child(
                    nsh_core::element::input()
                        .test_id("search-locale-editor")
                        .element_ref(&note.editor_ref)
                        .value(move || note.editor_text.get())
                        .on_change(move |text: &str| {
                            editor_note.editor_text.set(text.to_owned());
                        }),
                )
                .child(when(
                    move || note.search_open.get(),
                    move || search_overlay(note),
                ))
        })
}

#[component]
fn MissingSearchProbe() -> impl IntoElement {
    missing_search_window(snapshot_with_entries(critical_entries(false)))
}

#[component]
fn MissingCloseSearchProbe() -> impl IntoElement {
    missing_search_window(snapshot_with_entries(critical_entries(true)))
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

fn search_input(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-search-input")
        .expect("input")
        .unwrap_or("")
        .to_owned()
}

#[test]
fn canonical_accessible_name_is_locked_and_matches_english_ui_rendering() {
    let mut session = NoteSession::new(NoteSeed::default());
    let open = session.new_note(NoteKind::Md).expect("note");
    let line = SearchHit {
        open,
        display: 1,
        title: "alpha.md".to_owned(),
        position: SearchPosition::Line(1),
        snippet: "first needle".to_owned(),
    };
    let title = SearchHit {
        open,
        display: 1,
        title: "Untitled MD".to_owned(),
        position: SearchPosition::Title,
        snippet: "Untitled MD".to_owned(),
    };
    assert_eq!(SearchPosition::Title.label(), "Title");
    assert_eq!(SearchPosition::Line(2).label(), "Line 2");
    assert_eq!(line.accessible_name(), "#1 alpha.md; Line 1; first needle");
    assert_eq!(
        title.accessible_name(),
        "#1 Untitled MD; Title; Untitled MD"
    );
    let snapshot = LocaleSnapshot::bootstrap();
    for hit in [&line, &title] {
        let position = text_for(&snapshot, position_message(hit.position));
        assert_eq!(
            text_for(&snapshot, result_accessible_message(hit, &position)),
            hit.accessible_name(),
            "english UI composition must match the canonical helper"
        );
    }
}

#[test]
fn missing_catalog_search_shows_unavailable_and_keeps_controls_working() -> Result<(), String> {
    let mut app = start_probe::<MissingSearchProbe>("id:note-search-overlay")?;
    assert_eq!(acc_name(&app, "id:note-search-overlay")?, "[unavailable]");
    assert_eq!(acc_name(&app, "id:note-search-input")?, "[unavailable]");
    assert_eq!(acc_name(&app, "id:note-search-clear")?, "[unavailable]");
    assert_eq!(view_text(&app, "id:note-search-count"), "[unavailable]");
    assert_eq!(
        view_text(&app, "id:note-search-result-position-1"),
        "[unavailable]"
    );
    assert_eq!(acc_name(&app, "id:note-search-result-1")?, "[unavailable]");
    assert!(app.screen().enabled("id:note-search-clear")?);
    assert!(app.screen().enabled("id:note-search-close")?);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-1")?)
    );
    assert!(
        app.screen()
            .accessibility_state("id:note-search-result-1")?
            .selected
    );

    app.press("id:note-search-clear")?;
    assert_eq!(search_input(&app), "");
    assert!(app.screen().matches("text:[unavailable]")?);
    assert_eq!(view_text(&app, "id:note-search-empty"), "[unavailable]");
    app.type_text("id:note-search-input", "zzz")?;
    app.wait_for("id:note-search-no-results")?;
    assert_eq!(
        view_text(&app, "id:note-search-no-results"),
        "[unavailable]"
    );
    assert!(!present(&app, "id:note-search-count")?);
    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "x")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "[unavailable]");
    assert!(present(&app, "id:note-search-result-100")?);
    assert!(!present(&app, "id:note-search-result-101")?);

    app.clear("id:note-search-input")?;
    app.type_text("id:note-search-input", "needle")?;
    app.press_key("down")?;
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-2")?)
    );
    assert!(
        app.screen()
            .accessibility_state("id:note-search-result-2")?
            .selected
    );
    app.press_key("enter")?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-2")?)
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", std::time::Duration::from_secs(2))?;
    app.press_key("z")?;
    let editor = app
        .screen()
        .input_field_text("id:search-locale-editor")?
        .unwrap_or_default()
        .to_owned();
    assert!(editor.starts_with("needle one") && editor.ends_with('z'));
    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", std::time::Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn missing_critical_close_shows_unavailable_but_still_closes() -> Result<(), String> {
    let mut app = start_probe::<MissingCloseSearchProbe>("id:note-search-overlay")?;
    assert_eq!(acc_name(&app, "id:note-search-overlay")?, "[unavailable]");
    assert_eq!(view_text(&app, "id:note-search-result-1"), "[unavailable]");
    assert_eq!(acc_name(&app, "id:note-search-close")?, "[unavailable]");
    assert!(app.screen().enabled("id:note-search-close")?);
    app.press("id:note-search-close")?;
    app.wait_for_gone("id:note-search-overlay", std::time::Duration::from_secs(2))?;
    Ok(())
}

fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}
