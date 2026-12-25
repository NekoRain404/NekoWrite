//! Headless guard probes for the TeX memory-open picker.

use super::*;
use crate::note::{NoteFilePorts, NoteSeed};
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, Message, MessageId, RawMessage};
use nsh_core::ImageData;
use nsh_core::element::Root;
use nsh_core::picker::PickedFile;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

fn late_tex() -> PickedFile {
    PickedFile::new("late.tex", "text/x-tex", ImageData::new(b"late".to_vec()))
}

fn rendered(note: &NoteUi, id: Option<MessageId>) -> String {
    id.map(|id| text_for(&note.locale_snapshot.get_untracked(), Message::new(id)))
        .unwrap_or_default()
}

#[component]
fn FlowProbe() -> impl IntoElement {
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        NoteFilePorts::new(
            crate::startup_migration::unavailable_selected_file_port(),
            crate::startup_migration::unavailable_existing_file_port(),
            crate::startup_migration::unavailable_selected_file_read_port(),
        ),
        signal(None),
        signal(HOME_ROUTE_ID),
    );
    let existing = note.session.with(|session| session.new_tex()).expect("tex");
    let generation = note
        .session
        .with(|session| session.mount_editor(existing))
        .expect("mount");
    assert!(
        note.session
            .with(|session| session.tex_edit(existing, generation, None, "keep"))
            .is_ok()
    );
    note.session
        .with(|session| session.show_page(nekooffice_docs::Page::Home))
        .expect("home");
    note.sync();
    let revision_before = note.session.with(|session| {
        session
            .workspace
            .snapshot(existing)
            .expect("snapshot")
            .revision
    });
    note.open_ticket.set(7);
    note.open_pending.set(true);
    note.open_kind.set(Some(OpenKind::TexFile));
    note.open_phase.set(OpenPhase::DialogPending);
    note.panel_open.set(true);
    note.finish_open_tex_pick(7, vec![late_tex()]);
    let state_error = rendered(&note, note.open_error.get_untracked());
    let state_tabs = note.session.with(|session| session.view().tabs.len());
    let state_pending = note.open_pending.get_untracked();

    note.open_error.set(None);
    note.open_status.set(None);
    note.panel_open.set(false);
    note.open_ticket.set(8);
    note.open_pending.set(true);
    note.open_kind.set(Some(OpenKind::TexFile));
    note.open_phase.set(OpenPhase::DialogPending);
    note.finish_open_tex_pick(7, vec![late_tex()]);
    let stale_ticket = note.open_ticket.get_untracked();
    let stale_error = rendered(&note, note.open_error.get_untracked());
    let stale_status = rendered(&note, note.open_status.get_untracked());
    let stale_pending = note.open_pending.get_untracked();
    let stale_tabs = note.session.with(|session| session.view().tabs.len());
    let revision_after = note.session.with(|session| {
        session
            .workspace
            .snapshot(existing)
            .expect("snapshot")
            .revision
    });
    let body_after = note
        .session
        .with(|session| session.tex_tabs[&existing].source.view().to_owned());
    let unchanged = revision_before == revision_after && body_after == "keep";
    let summary = format!(
        "{state_tabs}|{state_pending}|{state_error}|{stale_ticket}|{stale_pending}|{stale_error}|{stale_status}|{stale_tabs}|{unchanged}"
    );
    nsh_core::element::desktop::window()
        .id("tex-open-flow-probe")
        .title("TeX open flow probe")
        .content(move || text(summary.clone()).test_id("tex-open-flow-probe"))
}

#[test]
fn state_changed_and_stale_ticket_paths_are_distinct() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<FlowProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:tex-open-flow-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:tex-open-flow-probe"))?
        .expect("probe")
        .name;
    assert_eq!(
        name,
        "1|false|The file was not opened because the window state changed; no tab was added.|8|true|||1|true"
    );
    Ok(())
}
#[component]
fn BeginGuardProbe() -> impl IntoElement {
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        NoteFilePorts::new(
            crate::startup_migration::unavailable_selected_file_port(),
            crate::startup_migration::unavailable_existing_file_port(),
            crate::startup_migration::unavailable_selected_file_read_port(),
        ),
        signal(None),
        signal(HOME_ROUTE_ID),
    );
    note.sync();

    note.save_phase.set(crate::note::SavePhase::DialogPending);
    note.begin_open_tex_pick();
    let save_blocked = !note.open_pending.get_untracked();
    note.save_phase.set(crate::note::SavePhase::Idle);

    note.save_copy_phase
        .set(crate::note::save_copy::SaveCopyPhase::DialogPending);
    note.begin_open_tex_pick();
    let copy_blocked = !note.open_pending.get_untracked();
    note.save_copy_phase
        .set(crate::note::save_copy::SaveCopyPhase::Idle);

    note.trash_loading.set(true);
    note.begin_open_tex_pick();
    let busy_blocked = !note.open_pending.get_untracked();
    note.trash_loading.set(false);

    let open = note.session.with(|session| session.new_tex()).expect("tex");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.trash_reservations
        .set(vec![crate::note::TrashReservation {
            open,
            revision: nekooffice_docs::Revision::default(),
            generation,
            discard: false,
            display_name: "x".to_owned(),
        }]);
    note.begin_open_tex_pick();
    let reservation_blocked = !note.open_pending.get_untracked();
    note.trash_reservations.set(Vec::new());

    let started = note
        .session
        .with(|session| session.tex_composition_started(open, generation))
        .is_ok();
    note.sync();
    note.open_error.set(None);
    note.begin_open_tex_pick();
    let ime_blocked = !note.open_pending.get_untracked()
        && note.open_error.get_untracked() == Some(MessageId::NoteInputPending);
    let summary = format!(
        "{save_blocked}|{copy_blocked}|{busy_blocked}|{reservation_blocked}|{started}|{ime_blocked}"
    );
    nsh_core::element::desktop::window()
        .id("tex-open-begin-guard-probe")
        .title("TeX open begin guard probe")
        .content(move || text(summary.clone()).test_id("tex-open-begin-guard-probe"))
}

#[test]
fn save_copy_trash_and_ime_guards_block_before_starting_a_picker() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<BeginGuardProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:tex-open-begin-guard-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:tex-open-begin-guard-probe"))?
        .expect("probe")
        .name;
    assert_eq!(name, "true|true|true|true|true|true");
    assert!(app.picks().is_empty());
    Ok(())
}

fn missing_catalog_snapshot() -> LocaleSnapshot {
    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical())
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
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).unwrap()]).unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    LocaleSnapshot::from_resolved(
        LocaleGeneration::initial(),
        nekooffice_localization::LocalePreference::System,
        resolved,
    )
}

#[component]
fn MissingCatalogProbe() -> impl IntoElement {
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        NoteFilePorts::new(
            crate::startup_migration::unavailable_selected_file_port(),
            crate::startup_migration::unavailable_existing_file_port(),
            crate::startup_migration::unavailable_selected_file_read_port(),
        ),
        signal(None),
        signal(HOME_ROUTE_ID),
    );
    note.locale_snapshot.set(missing_catalog_snapshot());
    note.sync();
    note.open_pending.set(true);
    note.open_kind.set(Some(OpenKind::TexFile));
    let pending = crate::note::tex_open_home::pending_text(note);
    let pending_kept = note.open_pending.get_untracked()
        && note.open_kind.get_untracked() == Some(OpenKind::TexFile);

    note.session
        .with(|session| session.next_document_seq = u64::MAX);
    note.open_ticket.set(3);
    note.open_phase.set(OpenPhase::DialogPending);
    note.finish_open_tex_pick(3, vec![late_tex()]);
    let error = rendered(&note, note.open_error.get_untracked());
    let pending_after = note.open_pending.get_untracked();
    let tabs = note.session.with(|session| session.view().tabs.len());
    let summary = format!("{pending}|{pending_kept}|{error}|{pending_after}|{tabs}");
    nsh_core::element::desktop::window()
        .id("tex-open-missing-probe")
        .title("TeX open missing catalog probe")
        .content(move || text(summary.clone()).test_id("tex-open-missing-probe"))
}

#[test]
fn missing_catalog_keeps_pending_and_exhausted_visible_state_with_placeholder() -> Result<(), String>
{
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<MissingCatalogProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:tex-open-missing-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:tex-open-missing-probe"))?
        .expect("probe")
        .name;
    assert_eq!(name, "[unavailable]|true|[unavailable]|false|0");
    Ok(())
}
