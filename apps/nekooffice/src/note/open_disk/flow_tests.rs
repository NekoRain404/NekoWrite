use super::*;
use crate::note::{NoteFilePorts, NoteKind, NoteSeed};
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;
use nekooffice_docs::Page;
use nekooffice_localization::{Message, MessageId};
use nsh_core::element::Root;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;
use std::path::PathBuf;

fn rendered(note: &NoteUi, id: Option<MessageId>) -> String {
    id.map(|id| text_for(&note.locale_snapshot.get_untracked(), Message::new(id)))
        .unwrap_or_default()
}

#[component]
fn GuardProbe() -> impl IntoElement {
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
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("note");
    let _generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.sync();
    let rename_before = note.rename_button_visible(open);
    let copy_before = note.save_copy_button_disabled();
    let home_before = note.home_actions_disabled();

    note.open_pending.set(true);
    note.open_phase.set(OpenPhase::ReadingDisk);
    note.open_kind.set(Some(OpenKind::DiskFile));
    note.open_ticket.set(1);
    let rename_after = note.rename_button_visible(open);
    let copy_after = note.save_copy_button_disabled();
    let home_after = note.home_actions_disabled();
    let save_reason = note.save_disabled_reason_text().unwrap_or_default();
    let save_disabled = note.save_disabled_untracked();
    note.begin_rename();
    let rename_started = note.rename_open.get_untracked().is_some();

    note.open_pending.set(false);
    note.open_phase.set(OpenPhase::Idle);
    note.open_kind.set(None);
    note.invalidate_rename();
    note.session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    note.sync();
    let state_home_clean = note.disk_state_changed();
    note.panel_open.set(true);
    let state_panel = note.disk_state_changed();
    note.open_pending.set(true);
    note.open_kind.set(Some(OpenKind::DiskFile));
    note.open_phase.set(OpenPhase::DialogPending);
    note.open_ticket.set(2);
    note.finish_open_disk_dialog(
        2,
        Ok(Some(vec![PathBuf::from("/tmp/nko-disk-probe/state.md")])),
    );
    let panel_error = rendered(&note, note.open_error.get_untracked());
    let panel_pending = note.open_pending.get_untracked();
    let panel_phase_idle = note.open_phase.get_untracked() == OpenPhase::Idle;
    note.panel_open.set(false);

    // IME pending blocks a new disk picker with exact feedback and zero state.
    note.session
        .with(|session| session.activate(open))
        .expect("activate");
    note.sync();
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("remount");
    let _ = note
        .session
        .with(|session| session.composition_started(open, generation));
    note.sync();
    note.open_error.set(None);
    note.begin_open_disk_pick();
    let ime_error = rendered(&note, note.open_error.get_untracked());
    let ime_pending = note.open_pending.get_untracked();
    let ime_phase_idle = note.open_phase.get_untracked() == OpenPhase::Idle;

    let summary = format!(
        "{rename_before}|{copy_before}|{home_before}|{rename_after}|{copy_after}|{home_after}|{save_reason}|{save_disabled}|{rename_started}|{state_home_clean}|{state_panel}|{panel_error}|{panel_pending}|{panel_phase_idle}|{ime_error}|{ime_pending}|{ime_phase_idle}"
    );
    nsh_core::element::desktop::window()
        .id("disk-guard-probe")
        .title("Disk guard probe")
        .content(move || text(summary.clone()).test_id("disk-guard-probe"))
}

#[test]
fn open_pending_guards_and_modal_state_changes_are_fail_closed() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<GuardProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:disk-guard-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:disk-guard-probe"))?
        .expect("probe node")
        .name;
    let snapshot = crate::snapshot::LocaleSnapshot::bootstrap();
    let render = |id| text_for(&snapshot, Message::new(id));
    let expected = format!(
        "true|false|false|false|true|true|{}|true|false|false|true|{}|false|true|{}|false|true",
        "Save is unavailable while a file selection is in progress.",
        render(OpenDiskError::StateChanged.message_id()),
        render(MessageId::NoteInputPending),
    );
    assert_eq!(name, expected);
    Ok(())
}

fn probe_note() -> NoteUi {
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

fn probe_snapshot() -> (String, nekooffice_platform::SelectedFileReadSnapshot) {
    use std::sync::OnceLock;
    static FIXTURE: OnceLock<(String, nekooffice_platform::SelectedFileReadSnapshot)> =
        OnceLock::new();
    FIXTURE
        .get_or_init(|| {
            let target = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../apps/desktop/src-tauri/target");
            let base = std::fs::canonicalize(target)
                .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
                .join("nko-disk-flow-probe");
            std::fs::create_dir_all(&base).expect("probe dir");
            let base = std::fs::canonicalize(base).expect("canonical probe dir");
            let path = base.join(format!("stale-{}.md", std::process::id()));
            std::fs::write(&path, b"stale-body").expect("write probe fixture");
            let path = path.to_str().expect("utf8 probe path").to_owned();
            let target = SelectedFileTarget::new(path.clone()).expect("probe target");
            let request = SelectedFileReadRequest::new(target, 1).expect("probe request");
            let snapshot = match nekooffice_platform::LinuxSelectedFileReadPort::new()
                .read_existing_file(&request, &CancelFlag::new())
            {
                SelectedFileReadOutcome::Read(snapshot) => snapshot,
                other => panic!("unexpected probe read outcome: {other:?}"),
            };
            (path, snapshot)
        })
        .clone()
}

#[component]
fn TicketCleanupProbe() -> impl IntoElement {
    use crate::note::note_file_lease::FileWorkerLease;
    use crate::note::note_open::OpenedNote;
    use nekooffice_docs::{CloseProgress, SaveTargetId};

    let note = probe_note();
    let target =
        SelectedFileTarget::new(PathBuf::from("/tmp/nko-disk-probe/ticket.md").into_os_string())
            .expect("ticket target");
    let lease_free = |note: NoteUi| FileWorkerLease::acquire(note.file_lease.get()).is_some();

    // Inner worker ticket mismatch must fail closed and clear ReadingDisk.
    note.open_pending.set(true);
    note.open_phase.set(OpenPhase::ReadingDisk);
    note.open_kind.set(Some(OpenKind::DiskFile));
    note.open_ticket.set(1);
    note.finish_open_disk_read(1, Ok((2, target.clone(), SelectedFileReadOutcome::Missing)));
    let inner = note.open_error.get_untracked() == Some(OpenDiskError::WorkerPanic.message_id());
    let inner_clean = !note.open_pending.get_untracked()
        && note.open_phase.get_untracked() == OpenPhase::Idle
        && note.open_kind.get_untracked().is_none()
        && note.view.get_untracked().tabs.is_empty()
        && lease_free(note);
    assert!(inner);

    // Guard mismatch with the same ticket also clears pending instead of
    // leaving ReadingDisk behind.
    note.open_error.set(None);
    note.open_pending.set(true);
    note.open_phase.set(OpenPhase::DialogPending);
    note.open_kind.set(Some(OpenKind::DiskFile));
    note.open_ticket.set(4);
    note.finish_open_disk_read(4, Ok((4, target.clone(), SelectedFileReadOutcome::Missing)));
    let guard = note.open_error.get_untracked() == Some(OpenDiskError::StateChanged.message_id());
    let guard_clean = !note.open_pending.get_untracked()
        && note.open_phase.get_untracked() == OpenPhase::Idle
        && note.open_kind.get_untracked().is_none()
        && lease_free(note);
    assert!(guard);

    // DialogPending navigation cancels the open; the late dialog answer is
    // dropped with zero worker and no feedback left behind.
    note.open_error.set(None);
    note.open_status.set(None);
    note.open_pending.set(true);
    note.open_phase.set(OpenPhase::DialogPending);
    note.open_kind.set(Some(OpenKind::DiskFile));
    note.open_ticket.set(5);
    note.navigate_page(Page::Templates);
    let nav_clear = !note.open_pending.get_untracked()
        && note.open_phase.get_untracked() == OpenPhase::Idle
        && note.open_kind.get_untracked().is_none()
        && note.open_error.get_untracked().is_none()
        && note.open_status.get_untracked().is_none()
        && lease_free(note);
    note.finish_open_disk_dialog(
        5,
        Ok(Some(vec![PathBuf::from("/tmp/nko-disk-probe/late.md")])),
    );
    let nav_late = !note.open_pending.get_untracked()
        && note.open_phase.get_untracked() == OpenPhase::Idle
        && note.open_error.get_untracked().is_none()
        && note.open_status.get_untracked().is_none()
        && note.view.get_untracked().tabs.is_empty()
        && matches!(
            note.view.get_untracked().active,
            nekooffice_docs::ActiveView::Page(Page::Templates)
        );

    // Closing the tab during DialogPending also invalidates and drops a late
    // dialog answer without a prompt or a new worker.
    let tab = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("tab");
    note.session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    note.sync();
    note.open_pending.set(true);
    note.open_phase.set(OpenPhase::DialogPending);
    note.open_kind.set(Some(OpenKind::DiskFile));
    note.open_ticket.set(6);
    note.invalidate_open();
    let closed = note
        .session
        .with(|session| session.begin_close_tab(tab))
        .expect("close tab");
    note.sync();
    let close_done = matches!(closed, CloseProgress::Done(_));
    note.finish_open_disk_dialog(
        6,
        Ok(Some(vec![PathBuf::from(
            "/tmp/nko-disk-probe/late-close.md",
        )])),
    );
    let close_late = !note.open_pending.get_untracked()
        && note.open_phase.get_untracked() == OpenPhase::Idle
        && note.open_error.get_untracked().is_none()
        && note.open_status.get_untracked().is_none()
        && note.view.get_untracked().prompt.is_none()
        && note.view.get_untracked().tabs.is_empty()
        && lease_free(note);

    // Old read ticket arriving after closing and reopening the same path must
    // be dropped without touching the fresh OpenId/tab/mappings.
    let (path, snapshot) = probe_snapshot();
    let disk_target = SelectedFileTarget::new(path.clone()).expect("disk target");
    let source = "stale-body";
    note.session
        .with(|session| {
            session.open_disk_file(
                OpenedNote {
                    kind: NoteKind::Md,
                    title: "stale.md".to_owned(),
                    raw_title: "stale.md".to_owned(),
                    source: source.to_owned(),
                },
                disk_target.clone(),
                SaveTargetId::new("open-file:1"),
                snapshot.clone(),
            )
        })
        .expect("old open");
    let old_open = note
        .session
        .with(|session| session.workspace.active_document())
        .expect("old id");
    note.open_ticket.set(1);
    note.session
        .with(|session| session.begin_close_tab(old_open))
        .expect("close old");
    note.sync();
    note.session
        .with(|session| {
            session.open_disk_file(
                OpenedNote {
                    kind: NoteKind::Md,
                    title: "stale.md".to_owned(),
                    raw_title: "stale.md".to_owned(),
                    source: source.to_owned(),
                },
                disk_target.clone(),
                SaveTargetId::new("open-file:2"),
                snapshot.clone(),
            )
        })
        .expect("reopen");
    let new_open = note
        .session
        .with(|session| session.workspace.active_document())
        .expect("new id");
    assert_ne!(old_open, new_open);
    let generation = note
        .session
        .with(|session| session.mount_editor(new_open))
        .expect("mount");
    note.session
        .with(|session| session.edit_from_editor(new_open, generation, None, "new-edit"))
        .expect("dirty new");
    note.open_ticket.set(2);
    note.open_error.set(None);
    note.open_status.set(None);
    note.sync();
    note.finish_open_disk_read(
        1,
        Ok((
            1,
            disk_target.clone(),
            SelectedFileReadOutcome::Read(snapshot.clone()),
        )),
    );
    let stale_ok = note.open_error.get_untracked().is_none()
        && note.open_status.get_untracked().is_none()
        && !note.open_pending.get_untracked()
        && note.open_phase.get_untracked() == OpenPhase::Idle
        && note.view.get_untracked().tabs.len() == 1
        && note.session.with(|session| {
            let Some(snap) = session.workspace.snapshot(new_open) else {
                return false;
            };
            snap.title == "stale.md"
                && snap.target == Some(SaveTargetId::new("open-file:2"))
                && snap.dirty
                && snap.revision.get() == 1
                && session.tabs.len() == 1
                && session.tabs[&new_open].source.assembled() == "new-edit"
                && session.disk_paths.len() == 1
                && session.disk_paths.get(std::ffi::OsStr::new(&path)) == Some(&new_open)
                && session.disk_objects.len() == 1
                && session.disk_objects.get(snapshot.object()) == Some(&new_open)
                && session.disk_documents.len() == 1
        })
        && lease_free(note);

    let summary = format!(
        "{inner}|{inner_clean}|{guard}|{guard_clean}|{nav_clear}|{nav_late}|{close_done}|{close_late}|{stale_ok}"
    );
    nsh_core::element::desktop::window()
        .id("disk-cleanup-probe")
        .title("Disk cleanup probe")
        .content(move || text(summary.clone()).test_id("disk-cleanup-probe"))
}

#[test]
fn worker_ticket_and_dialog_cancellation_cleanup_are_fail_closed() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<TicketCleanupProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:disk-cleanup-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:disk-cleanup-probe"))?
        .expect("probe node")
        .name;
    assert_eq!(name, "true|true|true|true|true|true|true|true|true");
    Ok(())
}

#[component]
fn OldTicketInterleaveProbe() -> impl IntoElement {
    use nsh_core::ImageData;
    use nsh_core::picker::PickedFile;

    let old_target =
        SelectedFileTarget::new(PathBuf::from("/tmp/nko-disk-probe/old.md").into_os_string())
            .expect("old target");
    let (path, snapshot) = probe_snapshot();
    let disk_target = SelectedFileTarget::new(path).expect("disk target");

    // Old ticket while a new Disk ReadingDisk + cancel slot is pending: the
    // old result is dropped, the new pending/cancel stay intact, and the new
    // result completes normally into a fresh tab.
    let note_a = probe_note();
    note_a
        .session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    note_a.sync();
    let cancel_a = CancelFlag::new();
    note_a.open_pending.set(true);
    note_a.open_phase.set(OpenPhase::ReadingDisk);
    note_a.open_kind.set(Some(OpenKind::DiskFile));
    note_a.open_ticket.set(2);
    note_a
        .disk_open_cancel
        .with(|slot| *slot = Some(cancel_a.clone()));
    note_a.finish_open_disk_read(
        1,
        Ok((1, old_target.clone(), SelectedFileReadOutcome::Missing)),
    );
    let a_preserved = note_a.open_pending.get_untracked()
        && note_a.open_phase.get_untracked() == OpenPhase::ReadingDisk
        && note_a.open_kind.get_untracked() == Some(OpenKind::DiskFile)
        && note_a.open_error.get_untracked().is_none()
        && note_a.open_status.get_untracked().is_none()
        && note_a
            .disk_open_cancel
            .with(|slot| slot.as_ref().is_some_and(|current| !current.is_cancelled()))
        && !cancel_a.is_cancelled()
        && note_a.view.get_untracked().tabs.is_empty();
    note_a.finish_open_disk_read(
        2,
        Ok((
            2,
            disk_target.clone(),
            SelectedFileReadOutcome::Read(snapshot.clone()),
        )),
    );
    let a_completed = !note_a.open_pending.get_untracked()
        && note_a.open_phase.get_untracked() == OpenPhase::Idle
        && note_a.open_kind.get_untracked().is_none()
        && note_a.open_error.get_untracked().is_none()
        && note_a.open_status.get_untracked().is_none()
        && note_a.disk_open_cancel.with(|slot| slot.is_none())
        && note_a.view.get_untracked().tabs.len() == 1
        && note_a
            .view
            .get_untracked()
            .active_doc
            .is_some_and(|doc| doc.opened_disk && doc.assembled == "stale-body");

    // Old ticket while a new Disk DialogPending + cancel slot is pending: the
    // new dialog state and cancel slot survive, and its own answer is
    // processed normally instead of being dropped as WorkerPanic/StateChanged.
    let note_b = probe_note();
    note_b
        .session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    note_b.sync();
    let cancel_b = CancelFlag::new();
    note_b.open_pending.set(true);
    note_b.open_phase.set(OpenPhase::DialogPending);
    note_b.open_kind.set(Some(OpenKind::DiskFile));
    note_b.open_ticket.set(4);
    note_b
        .disk_open_cancel
        .with(|slot| *slot = Some(cancel_b.clone()));
    note_b.finish_open_disk_read(
        3,
        Ok((3, old_target.clone(), SelectedFileReadOutcome::Missing)),
    );
    let b_preserved = note_b.open_pending.get_untracked()
        && note_b.open_phase.get_untracked() == OpenPhase::DialogPending
        && note_b.open_kind.get_untracked() == Some(OpenKind::DiskFile)
        && note_b.open_error.get_untracked().is_none()
        && note_b.open_status.get_untracked().is_none()
        && note_b
            .disk_open_cancel
            .with(|slot| slot.as_ref().is_some_and(|current| !current.is_cancelled()))
        && !cancel_b.is_cancelled()
        && note_b.view.get_untracked().tabs.is_empty();
    note_b.finish_open_disk_dialog(
        4,
        Ok(Some(vec![PathBuf::from(
            "/tmp/nko-disk-probe/../invalid.md",
        )])),
    );
    let b_completed = !note_b.open_pending.get_untracked()
        && note_b.open_phase.get_untracked() == OpenPhase::Idle
        && note_b.open_kind.get_untracked().is_none()
        && note_b.open_error.get_untracked() == Some(OpenDiskError::PathInvalid.message_id())
        && note_b.open_status.get_untracked().is_none()
        && note_b.disk_open_cancel.with(|slot| slot.is_none())
        && note_b.view.get_untracked().tabs.is_empty();

    // Old ticket while a new MemoryCopy DialogPending is pending: the memory
    // copy dialog state survives and its own pick result completes normally.
    let note_c = probe_note();
    note_c
        .session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    note_c.sync();
    let cancel_c = CancelFlag::new();
    note_c.open_pending.set(true);
    note_c.open_phase.set(OpenPhase::DialogPending);
    note_c.open_kind.set(Some(OpenKind::MemoryCopy));
    note_c.open_ticket.set(6);
    note_c
        .disk_open_cancel
        .with(|slot| *slot = Some(cancel_c.clone()));
    note_c.finish_open_disk_read(5, Ok((5, old_target, SelectedFileReadOutcome::Missing)));
    let c_preserved = note_c.open_pending.get_untracked()
        && note_c.open_phase.get_untracked() == OpenPhase::DialogPending
        && note_c.open_kind.get_untracked() == Some(OpenKind::MemoryCopy)
        && note_c.open_error.get_untracked().is_none()
        && note_c.open_status.get_untracked().is_none()
        && note_c
            .disk_open_cancel
            .with(|slot| slot.as_ref().is_some_and(|current| !current.is_cancelled()))
        && !cancel_c.is_cancelled()
        && note_c.view.get_untracked().tabs.is_empty();
    note_c.finish_open_pick(
        6,
        vec![PickedFile::new(
            "copy.md",
            "text/markdown",
            ImageData::new(b"copy".to_vec()),
        )],
    );
    let c_completed = !note_c.open_pending.get_untracked()
        && note_c.open_phase.get_untracked() == OpenPhase::Idle
        && note_c.open_kind.get_untracked().is_none()
        && note_c.open_error.get_untracked().is_none()
        && note_c.open_status.get_untracked().is_none()
        && !cancel_c.is_cancelled()
        && note_c.view.get_untracked().tabs.len() == 1
        && note_c
            .view
            .get_untracked()
            .active_doc
            .is_some_and(|doc| doc.opened_copy && doc.assembled == "copy");

    let summary = format!(
        "{a_preserved}|{a_completed}|{b_preserved}|{b_completed}|{c_preserved}|{c_completed}"
    );
    nsh_core::element::desktop::window()
        .id("disk-interleave-probe")
        .title("Disk interleave probe")
        .content(move || text(summary.clone()).test_id("disk-interleave-probe"))
}

#[test]
fn stale_ticket_never_clobbers_new_disk_or_memory_open_pending() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<OldTicketInterleaveProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:disk-interleave-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:disk-interleave-probe"))?
        .expect("probe node")
        .name;
    assert_eq!(name, "true|true|true|true|true|true");
    Ok(())
}
