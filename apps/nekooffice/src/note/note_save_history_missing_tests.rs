//! Internal hosts for helper-only save-history missing-catalog and hidden-reason checks.

use super::note_save_history_policy::{
    HistoryLoadPhase, HistorySelection, HistoryUnavailableReason, RESTORE_OPEN_FAILED,
    RESTORE_READBACK_MISMATCH, RESTORE_READBACK_UNVERIFIED, RestoreWorkerOutcome,
};
use super::note_save_history_view::save_history_button;
use super::{NoteFilePorts, NoteKind, NoteSeed, NoteUi, save_history_panel};
use crate::route::HOME_ROUTE_ID;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, LanguageTag, LocalePreference, Message, MessageId, RawMessage,
};
use nekooffice_platform::Fingerprint;
use nekooffice_platform::save_history::{
    HistoryDocumentKey, HistoryProvenance, HistoryVersionId, HistoryVersionState,
    HistoryVersionSummary,
};
use nekooffice_platform::{
    CancelFlag, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteRequest,
};
use nsh_core::element::{Root, on_key_with};
use nsh_core::keymap::When;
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

fn builtin_snapshot(locale: &str) -> LocaleSnapshot {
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

fn make_note_with_locale(locale: Signal<LocaleSnapshot>) -> NoteUi {
    let ports = NoteFilePorts::new(
        crate::startup_migration::unavailable_selected_file_port(),
        crate::startup_migration::unavailable_existing_file_port(),
        crate::startup_migration::unavailable_selected_file_read_port(),
    )
    .with_history_access(super::note_save::test_ports::test_history());
    NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        ports,
        signal(None),
        signal(HOME_ROUTE_ID),
    )
    .with_locale_snapshot(locale)
}

fn open_note(note: NoteUi) -> nekooffice_docs::OpenId {
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("note");
    let _ = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.sync();
    open
}

fn summary() -> HistoryVersionSummary {
    HistoryVersionSummary {
        document_key: HistoryDocumentKey::new("history-doc").expect("doc"),
        version_id: HistoryVersionId::new("00000000000000000001-00000000000000000000000000000000")
            .expect("version"),
        sequence: 1,
        captured_at_ms: 123,
        bytes_len: 24,
        state: HistoryVersionState::Unique,
        old_fingerprint: Fingerprint("old".to_owned()),
        candidate_fingerprint: Fingerprint("new".to_owned()),
        provenance: HistoryProvenance::CurrentDocument,
    }
}

fn start_probe(root: Root) -> Result<Headless, String> {
    start_probe_width(root, 960.0)
}

fn start_probe_width(root: Root, width: f32) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(640.0)),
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

fn wait_name(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if acc_name(app, selector)? == expected {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} == {expected:?}; got {:?}",
                acc_name(app, selector)
            ));
        }
        app.next_change(std::time::Duration::from_millis(20))?;
    }
}

fn bind_locale_key(key: &'static str, signal: Signal<LocaleSnapshot>, snapshot: LocaleSnapshot) {
    on_key_with(
        key,
        KeyOptions {
            when: When::Always,
            ..Default::default()
        },
        move |_| signal.set(snapshot.clone()),
    );
}

fn history_note(locale: Signal<LocaleSnapshot>) -> NoteUi {
    let note = make_note_with_locale(locale);
    let _ = open_note(note);
    let mut entry = summary();
    entry.provenance = HistoryProvenance::EarlierPathNeedConfirm;
    note.history_open.set(true);
    note.history_phase.set(HistoryLoadPhase::Ready);
    note.history_confirm.set(true);
    note.history_selected.set(Some(HistorySelection {
        document_key: entry.document_key.clone(),
        version_id: entry.version_id.clone(),
    }));
    note.history_versions.set(vec![entry]);
    note
}

#[component]
fn MissingHistoryHostProbe() -> impl IntoElement {
    let locale = signal(critical_only_snapshot());
    let note = history_note(locale);
    nsh_core::element::desktop::window()
        .id("note-save-history-missing-host")
        .title("Note save history missing host")
        .content(move || {
            bind_locale_key("f1", locale, builtin_snapshot("zh-CN"));
            bind_locale_key("f2", locale, builtin_snapshot("ja"));
            bind_locale_key("f3", locale, builtin_snapshot("es"));
            bind_locale_key("f4", locale, critical_only_snapshot());
            view()
                .flex_col()
                .child(save_history_button(note))
                .child(save_history_panel(note))
        })
}

#[test]
fn missing_catalog_panel_renders_placeholders_and_keeps_controls_operable() -> Result<(), String> {
    let mut app = start_probe(Root::of::<MissingHistoryHostProbe>())?;
    app.wait_for("id:note-save-history-panel")?;
    for selector in [
        "id:note-save-history",
        "id:note-save-history-panel",
        "id:note-save-history-title",
        "id:note-save-history-description",
        "id:note-save-history-confirm",
        "id:note-save-history-restore",
        "id:note-save-history-close",
        "id:note-save-history-row-label-0",
        "id:note-save-history-row-provenance-0",
        "id:note-save-history-row-state-0",
    ] {
        let name = acc_name(&app, selector)?;
        if selector == "id:note-save-history-close" {
            assert_eq!(name, "x", "Close is still a critical existing ID");
        } else {
            assert_eq!(name, "[unavailable]", "{selector}");
        }
    }
    assert!(app.screen().enabled("id:note-save-history-restore")?);
    assert!(app.screen().enabled("id:note-save-history-close")?);
    assert!(app.screen().enabled("id:note-save-history-row-0")?);

    for (key, locale) in [("f1", "zh-CN"), ("f2", "ja"), ("f3", "es")] {
        app.press_key(key)?;
        wait_name(
            &mut app,
            "id:note-save-history-title",
            &crate::selector::text_for(
                &builtin_snapshot(locale),
                Message::new(MessageId::NoteSaveHistoryTitle),
            ),
        )?;
        assert_eq!(
            acc_name(&app, "id:note-save-history-panel")?,
            crate::selector::text_for(
                &builtin_snapshot(locale),
                Message::new(MessageId::NoteSaveHistoryTitle),
            )
        );
        assert_eq!(
            acc_name(&app, "id:note-save-history")?,
            crate::selector::text_for(
                &builtin_snapshot(locale),
                Message::new(MessageId::NoteSaveHistoryAction),
            )
        );
    }
    app.press_key("f4")?;
    wait_name(&mut app, "id:note-save-history-title", "[unavailable]")?;
    Ok(())
}

fn layout_inside(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} hidden/clipped at {width}: {layout:?}"
    );
    let b = layout.bounds;
    assert!(
        b.size.width.0 > 0.0 && b.size.height.0 > 0.0,
        "{selector} zero size: {b:?}"
    );
    assert!(
        b.origin.x.0 >= -0.5
            && b.origin.y.0 >= -0.5
            && b.origin.x.0 + b.size.width.0 <= width + 0.5
            && b.origin.y.0 + b.size.height.0 <= 640.5,
        "{selector} outside {width}x640: {b:?}"
    );
    Ok(())
}

#[component]
fn RestoreOutcomeMappingProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("en"));
    let mismatch = make_note_with_locale(locale);
    let mismatch_open = open_note(mismatch);
    mismatch.history_restore_pending.set(true);
    mismatch.open_ticket.set(1);
    mismatch.finish_history_restore_worker(1, mismatch_open, RestoreWorkerOutcome::CreatedMismatch);
    let mismatch_ok =
        mismatch.history_restore_error.get_untracked() == Some(RESTORE_READBACK_MISMATCH);
    let unverified = make_note_with_locale(locale);
    let unverified_open = open_note(unverified);
    unverified.history_restore_pending.set(true);
    unverified.open_ticket.set(1);
    unverified.finish_history_restore_worker(
        1,
        unverified_open,
        RestoreWorkerOutcome::CreatedUnverified,
    );
    let unverified_ok =
        unverified.history_restore_error.get_untracked() == Some(RESTORE_READBACK_UNVERIFIED);
    let base_dir = std::env::var("CARGO_TARGET_TMPDIR")
        .or_else(|_| std::env::var("CARGO_TARGET_DIR"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../apps/desktop/src-tauri/target")
        });
    std::fs::create_dir_all(&base_dir).expect("baseline dir");
    let base = base_dir.join(format!("nko-restore-open-failed-{}.md", std::process::id()));
    let _ = std::fs::remove_file(&base);
    let open_failed_target =
        SelectedFileTarget::new(base.as_os_str().to_os_string()).expect("target");
    let request = SelectedFileWriteRequest::new(open_failed_target.clone(), b"x".to_vec(), 1)
        .expect("write request");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    let baseline = creation.created_baseline().expect("baseline").clone();
    let _ = std::fs::remove_file(&base);
    let open_failed = make_note_with_locale(locale);
    let open_failed_open = open_note(open_failed);
    open_failed.history_restore_pending.set(true);
    open_failed.open_ticket.set(1);
    open_failed.finish_history_restore_worker(
        1,
        open_failed_open,
        RestoreWorkerOutcome::CreatedVerified {
            target: open_failed_target,
            baseline: baseline.clone(),
            bytes: vec![0xff],
            content_fingerprint: baseline.content().0.clone(),
        },
    );
    let open_failed_ok =
        open_failed.history_restore_error.get_untracked() == Some(RESTORE_OPEN_FAILED);
    let summary = format!("{mismatch_ok}|{unverified_ok}|{open_failed_ok}");
    nsh_core::element::desktop::window()
        .id("note-save-history-outcome-probe")
        .content(move || text(summary.clone()).test_id("note-save-history-outcome-probe"))
}

fn bind_note_key(key: &'static str, note: NoteUi, apply: impl Fn(NoteUi) + 'static) {
    on_key_with(
        key,
        KeyOptions {
            when: When::Always,
            ..Default::default()
        },
        move |_| apply(note),
    );
}

#[component]
fn HistoryStateLayoutProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("es"));
    let note = history_note(locale);
    nsh_core::element::desktop::window()
        .id("note-save-history-state-layout-host")
        .content(move || {
            bind_note_key("1", note, |n| {
                n.history_phase.set(HistoryLoadPhase::Loading);
                n.history_restore_pending.set(false);
                n.history_restore_error.set(None);
            });
            bind_note_key("2", note, |n| {
                n.history_phase.set(HistoryLoadPhase::Unavailable);
                n.save_history_load_error.set(None);
            });
            bind_note_key("3", note, |n| {
                n.history_phase.set(HistoryLoadPhase::Error);
                n.save_history_load_error.set(None);
            });
            bind_note_key("4", note, |n| {
                n.history_phase.set(HistoryLoadPhase::Ready);
                n.history_versions.set(Vec::new());
                n.history_restore_pending.set(false);
                n.history_restore_error.set(None);
            });
            bind_note_key("5", note, |n| {
                n.history_phase.set(HistoryLoadPhase::Ready);
                n.history_restore_pending.set(true);
                n.history_restore_error.set(None);
            });
            bind_note_key("6", note, |n| {
                n.history_restore_pending.set(false);
                n.history_restore_error.set(Some(RESTORE_READBACK_MISMATCH));
            });
            bind_note_key("7", note, |n| {
                n.history_restore_pending.set(false);
                n.history_restore_error.set(Some(RESTORE_OPEN_FAILED));
            });
            view()
                .w_full()
                .child(save_history_button(note))
                .child(save_history_panel(note))
        })
}

#[test]
fn helper_history_states_fit_420_and_960_longest_copy() -> Result<(), String> {
    for width in [420.0_f32, 960.0] {
        let mut app = start_probe_width(Root::of::<HistoryStateLayoutProbe>(), width)?;
        app.wait_for("id:note-save-history-panel")?;
        for selector in [
            "id:note-save-history",
            "id:note-save-history-panel",
            "id:note-save-history-title",
            "id:note-save-history-description",
            "id:note-save-history-restore",
            "id:note-save-history-close",
        ] {
            layout_inside(&app, selector, width)?;
        }
        for (key, state_selector) in [
            ("1", "id:note-save-history-loading"),
            ("2", "id:note-save-history-unavailable"),
            ("3", "id:note-save-history-error"),
            ("4", "id:note-save-history-empty"),
            ("5", "id:note-save-history-restore-pending"),
            ("6", "id:note-save-history-restore-error"),
            ("7", "id:note-save-history-restore-error"),
        ] {
            app.press_key(key)?;
            app.wait_for(state_selector)?;
            layout_inside(&app, state_selector, width)?;
            if key == "3" {
                layout_inside(&app, "id:note-save-history-retry", width)?;
            }
            assert!(!acc_name(&app, state_selector)?.is_empty());
        }
    }
    Ok(())
}

#[component]
fn HiddenReasonProbe() -> impl IntoElement {
    let note = make_note_with_locale(signal(builtin_snapshot("en")));
    let page = note.save_history_disabled_reason() == Some(HistoryUnavailableReason::Page);
    let _ = open_note(note);
    let no_binding =
        note.save_history_disabled_reason() == Some(HistoryUnavailableReason::NoBinding);
    let restore_page =
        note.history_restore_disabled_reason() == Some(HistoryUnavailableReason::Page);
    let id = MessageId::NoteSaveHistoryVersionRow;
    let bad = crate::selector::text_for(
        &builtin_snapshot("en"),
        Message::with_text(id, "sequence", "1"),
    ) == "[unavailable]";
    let missing = crate::selector::text_for(
        &critical_only_snapshot(),
        Message::with_texts(
            id,
            &[
                ("sequence", "1"),
                ("bytes", "24"),
                ("captured_at_ms", "123"),
            ],
        ),
    ) == "[unavailable]";
    let lease_note = make_note_with_locale(signal(builtin_snapshot("en")));
    let _lease = super::note_file_lease::FileWorkerLease::acquire(lease_note.file_lease.get());
    let lease_busy =
        lease_note.save_history_disabled_reason() == Some(HistoryUnavailableReason::LeaseBusy);
    let summary = format!("{page}|{no_binding}|{restore_page}|{bad}|{missing}|{lease_busy}");
    nsh_core::element::desktop::window()
        .id("note-save-history-hidden-reason-probe")
        .content(move || text(summary.clone()).test_id("note-save-history-hidden-reason-probe"))
}

#[test]
fn hidden_reasons_and_bad_row_arguments_are_safe() -> Result<(), String> {
    let mut app = start_probe(Root::of::<HiddenReasonProbe>())?;
    app.wait_for("id:note-save-history-hidden-reason-probe")?;
    assert_eq!(
        acc_name(&app, "id:note-save-history-hidden-reason-probe")?,
        "true|true|true|true|true|true"
    );
    Ok(())
}

#[test]
fn helper_only_readback_outcomes_map_without_app_root() -> Result<(), String> {
    let mut app = start_probe(Root::of::<RestoreOutcomeMappingProbe>())?;
    app.wait_for("id:note-save-history-outcome-probe")?;
    assert_eq!(
        acc_name(&app, "id:note-save-history-outcome-probe")?,
        "true|true|true"
    );
    Ok(())
}
