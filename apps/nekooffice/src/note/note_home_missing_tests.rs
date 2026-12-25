//! Internal missing-catalog host for the Home/editor/default-title slice.
//!
//! AppProps has no catalog injection and LocaleService::with_catalogs is
//! crate-private, so this test module sets a synthetic LocaleSnapshot directly
//! on NoteUi and mounts the real view builders through Headless probes.

use super::note_editor::document_panel;
use super::note_tabs_tex::resolve_title;
use super::open_disk::{OpenKind, OpenPhase};
use super::open_flow_view::{home_section, templates_notice};
use super::tab_strip;
use super::{NoteFilePorts, NoteKind, NoteSeed, NoteSession, NoteUi, TabTitleKind};
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
use nekooffice_docs::SaveTargetId;
use nekooffice_localization::{
    Catalog, CatalogSet, LanguageTag, LocalePreference, Message, MessageId, RawMessage,
};
use nekooffice_platform::{
    CancelFlag, LinuxSelectedFileReadPort, SelectedFileReadOutcome, SelectedFileReadPort,
    SelectedFileReadRequest, SelectedFileTarget,
};
use nsh_core::element::Root;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

fn critical_only_snapshot() -> LocaleSnapshot {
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
        LocalePreference::System,
        resolved,
    )
}

fn make_note() -> NoteUi {
    NoteUi::new(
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
    )
}

fn start_probe(root: Root) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(root)
    };
    Headless::start(config).map_err(|error| error.to_string())
}

fn acc_name(app: &Headless, selector: &str) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some(selector))?
        .ok_or_else(|| format!("missing {selector}"))?
        .name)
}

#[component]
fn MissingHomeProbe() -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(critical_only_snapshot());
    note.sync();
    note.open_status.set(Some(MessageId::NoteOpenCancelled));
    note.open_error.set(Some(MessageId::NoteOpenTooLargeMemory));
    note.new_failed.set(true);
    nsh_core::element::desktop::window()
        .id("note-home-missing-probe")
        .title("Note home missing catalog probe")
        .content(move || {
            view()
                .flex_col()
                .child(home_section(note))
                .child(templates_notice(note))
        })
}

#[component]
fn MissingHomePendingProbe() -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(critical_only_snapshot());
    note.sync();
    note.open_pending.set(true);
    note.open_kind.set(Some(OpenKind::DiskFile));
    note.open_phase.set(OpenPhase::ReadingDisk);
    let pending_note = make_note();
    pending_note.locale_snapshot.set(critical_only_snapshot());
    pending_note.open_kind.set(Some(OpenKind::MemoryCopy));
    let pending = super::tex_open_home::pending_text(pending_note);
    nsh_core::element::desktop::window()
        .id("note-home-pending-missing-probe")
        .title("Note home pending missing catalog probe")
        .content(move || {
            view()
                .flex_col()
                .child(home_section(note))
                .child(text(pending.clone()).test_id("note-pending-text-probe"))
        })
}

#[component]
fn MissingEditorProbe() -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(critical_only_snapshot());
    note.new_note(NoteKind::Md);
    note.edit_error.set(true);
    nsh_core::element::desktop::window()
        .id("note-editor-missing-probe")
        .title("Note editor missing catalog probe")
        .content(move || {
            view()
                .flex_col()
                .child(tab_strip(note))
                .child(document_panel(note))
        })
}

#[component]
fn MissingDiskNoticeProbe() -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(critical_only_snapshot());
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target");
    let dir = std::fs::canonicalize(dir).expect("target dir");
    let path = dir.join("nko-missing-disk.md");
    std::fs::write(&path, b"disk").expect("write disk fixture");
    let target = SelectedFileTarget::new(path.to_str().expect("path")).expect("disk target");
    let request = SelectedFileReadRequest::new(target.clone(), 1).expect("disk request");
    let snapshot =
        match LinuxSelectedFileReadPort::new().read_existing_file(&request, &CancelFlag::new()) {
            SelectedFileReadOutcome::Read(snapshot) => snapshot,
            other => panic!("unexpected read: {other:?}"),
        };
    let opened = super::note_open::OpenedNote {
        kind: NoteKind::Md,
        title: "disk.md".to_owned(),
        raw_title: "disk.md".to_owned(),
        source: "disk".to_owned(),
    };
    let _ = note.session.with(|session| {
        session.open_disk_file(opened, target, SaveTargetId::new("missing:disk"), snapshot)
    });
    note.sync();
    nsh_core::element::desktop::window()
        .id("note-disk-missing-probe")
        .title("Note disk missing catalog probe")
        .content(move || document_panel(note))
}

#[component]
fn MissingCopyNoticeProbe() -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(critical_only_snapshot());
    let open = note
        .session
        .with(|session| session.open_source(NoteKind::Md, "copy.md", "body"))
        .expect("copy");
    let _ = note.session.with(|session| session.activate(open));
    note.sync();
    nsh_core::element::desktop::window()
        .id("note-copy-missing-probe")
        .title("Note copy missing catalog probe")
        .content(move || document_panel(note))
}

#[test]
fn missing_catalog_keeps_home_controls_enabled_and_renders_placeholder() -> Result<(), String> {
    let mut app = start_probe(Root::of::<MissingHomeProbe>())?;
    app.wait_for("id:note-home-notice")?;
    for selector in [
        "id:note-home-notice",
        "id:note-home-open-file",
        "id:note-open-status",
        "id:note-open-error",
        "id:note-new-failed",
        "id:note-templates-notice",
    ] {
        assert_eq!(acc_name(&app, selector)?, "[unavailable]", "{selector}");
    }
    assert!(app.screen().enabled("id:note-home-open-file")?);
    assert!(app.screen().enabled("id:note-home-new-md")?);
    assert!(app.screen().enabled("id:note-home-new-mdx")?);
    assert!(app.screen().enabled("id:note-home-open-disk-file")?);
    Ok(())
}

#[test]
fn missing_catalog_pending_and_reading_show_placeholder_without_losing_state() -> Result<(), String>
{
    let mut app = start_probe(Root::of::<MissingHomePendingProbe>())?;
    app.wait_for("id:note-open-reading")?;
    assert_eq!(acc_name(&app, "id:note-open-reading")?, "[unavailable]");
    assert!(!app.screen().matches("id:note-open-pending")?);
    assert_eq!(
        acc_name(&app, "id:note-pending-text-probe")?,
        "[unavailable]"
    );
    Ok(())
}

#[test]
fn missing_catalog_editor_and_default_title_are_placeholder_not_empty() -> Result<(), String> {
    let mut app = start_probe(Root::of::<MissingEditorProbe>())?;
    app.wait_for("id:note-editor")?;
    for selector in [
        "id:note-tab-1",
        "id:note-doc-title",
        "id:note-dirty-status",
        "id:note-revision",
        "id:note-edit-error",
        "id:note-memory-source-title",
    ] {
        let name = acc_name(&app, selector)?;
        assert!(!name.is_empty(), "{selector} must not be empty");
        assert!(name.contains("[unavailable]"), "{selector}: {name}");
    }
    assert_eq!(acc_name(&app, "id:note-editor")?, "[unavailable]");
    assert_eq!(acc_name(&app, "id:note-tab-close-1")?, "[unavailable]");
    assert_eq!(
        app.screen().input_field_text("text:[unavailable]")?,
        Some(""),
        "editor placeholder selector must match the empty input"
    );
    assert_eq!(
        resolve_title(
            &critical_only_snapshot(),
            TabTitleKind::NoteUntitledMd,
            "Untitled MD",
        ),
        "[unavailable]"
    );
    assert_eq!(
        resolve_title(
            &critical_only_snapshot(),
            TabTitleKind::NoteUntitledMdx,
            "Untitled MDX",
        ),
        "[unavailable]"
    );
    assert_eq!(
        resolve_title(&critical_only_snapshot(), TabTitleKind::Literal, "x.md"),
        "x.md"
    );
    Ok(())
}

#[test]
fn missing_catalog_copy_notice_is_placeholder() -> Result<(), String> {
    let mut app = start_probe(Root::of::<MissingCopyNoticeProbe>())?;
    app.wait_for("id:note-open-copy-notice")?;
    assert_eq!(acc_name(&app, "id:note-open-copy-notice")?, "[unavailable]");
    Ok(())
}

#[test]
fn missing_catalog_default_title_and_literal_stay_distinct() {
    let snapshot = critical_only_snapshot();
    assert_eq!(
        resolve_title(&snapshot, TabTitleKind::NoteUntitledMd, "Untitled MD"),
        "[unavailable]"
    );
    assert_eq!(
        resolve_title(&snapshot, TabTitleKind::Literal, "Untitled MD"),
        "Untitled MD"
    );
    assert_ne!(
        text_for(&snapshot, Message::new(MessageId::NoteUntitledMd)),
        ""
    );
}

#[test]
fn missing_catalog_disk_notice_shows_placeholder() -> Result<(), String> {
    let mut app = start_probe(Root::of::<MissingDiskNoticeProbe>())?;
    app.wait_for("id:note-open-disk-notice")?;
    assert_eq!(acc_name(&app, "id:note-open-disk-notice")?, "[unavailable]");
    assert_eq!(
        acc_name(&app, "id:note-memory-source-title")?,
        "[unavailable]"
    );
    Ok(())
}

#[test]
fn all_eight_open_error_ids_render_exact_english() {
    use super::note_open::OpenError;
    let snapshot = LocaleSnapshot::bootstrap();
    for (error, expected) in [
        (
            OpenError::TooLarge,
            "The selected file is larger than the 8 MiB memory-only limit; no tab was opened.",
        ),
        (
            OpenError::UnsupportedExtension,
            "The selected file is not a .md or .mdx file; no tab was opened.",
        ),
        (
            OpenError::InvalidText,
            "The selected file is not valid UTF-8 text; no tab was opened.",
        ),
        (
            OpenError::Unreadable,
            "The selected file could not be read; no tab was opened.",
        ),
        (
            OpenError::StatusChanged,
            "The file was not opened because the window state changed; no tab was added.",
        ),
        (
            OpenError::TicketExhausted,
            "Could not start the file selection because the in-memory ticket is exhausted; no tab was opened.",
        ),
        (
            OpenError::SequenceExhausted,
            "Could not open a new memory tab: the in-memory document sequence is exhausted.",
        ),
        (
            OpenError::InputPending,
            "Finish (Enter) or cancel (Esc) the input method composition first.",
        ),
    ] {
        assert_eq!(
            text_for(&snapshot, Message::new(error.message_id())),
            expected
        );
    }
}

#[test]
fn title_kind_tracks_default_literal_open_and_rename() {
    let mut session = NoteSession::new(NoteSeed::default());
    let md = session.new_note(NoteKind::Md).expect("md");
    assert_eq!(
        session.view().active_doc.as_ref().unwrap().title_kind,
        TabTitleKind::NoteUntitledMd
    );
    let mdx = session.new_note(NoteKind::Mdx).expect("mdx");
    assert_eq!(
        session.view().active_doc.as_ref().unwrap().title_kind,
        TabTitleKind::NoteUntitledMdx
    );
    let opened = session
        .open_source(NoteKind::Md, "literal.md", "body")
        .expect("open");
    assert_eq!(
        session.view().active_doc.as_ref().unwrap().title_kind,
        TabTitleKind::Literal
    );
    for (open, title) in [(md, "renamed"), (mdx, "renamed mdx"), (opened, "changed")] {
        assert_eq!(session.rename(open, title.to_owned()), Ok(()));
        let tab = session
            .view()
            .tabs
            .into_iter()
            .find(|tab| tab.open == open)
            .expect("tab");
        assert_eq!(tab.title_kind, TabTitleKind::Literal);
    }
}
