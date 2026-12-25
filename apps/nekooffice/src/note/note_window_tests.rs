use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nekooffice_docs::{ActiveView, OpenId, Page};
use nekooffice_platform::{CancelFlag, SelectedFileReadOutcome, SelectedFileTarget};
use nsh_base::button;
use nsh_core::ImageData;
use nsh_core::element::Root;
use nsh_core::picker::PickedFile;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use super::super::open_disk::{OpenKind, OpenPhase};
use super::*;
use crate::note::note_save::SAVE_STATE_CHANGED_TEXT;
use crate::note::{
    CLOSE_SAVE_PENDING, NoteFilePorts, NoteKind, NoteSeed, SaveContext, SavePhase, tab_strip,
};
use crate::route::HOME_ROUTE_ID;
use crate::startup_migration::{
    unavailable_existing_file_port as existing, unavailable_selected_file_port as selected,
    unavailable_selected_file_read_port as read,
};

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

fn open_note(note: &NoteUi, dirty: bool) -> OpenId {
    let open = note
        .session
        .with(|session| session.new_note(NoteKind::Md))
        .expect("note");
    if dirty {
        let generation = note
            .session
            .with(|session| session.mount_editor(open))
            .expect("mount");
        note.session
            .with(|session| session.edit_from_editor(open, generation, None, "body"))
            .expect("edit");
    }
    note.sync();
    open
}

fn arm_dialog(note: &NoteUi, open: OpenId) {
    let captured = note
        .session
        .with(|session| session.capture_active_save())
        .expect("capture");
    let display = note
        .session
        .with(|session| session.tab_display(open))
        .expect("display");
    note.open_ticket.set(1);
    note.save_ticket.set(Some(1));
    note.save_phase.set(SavePhase::DialogPending);
    note.save_context.with(|slot| {
        *slot = Some(SaveContext {
            ticket: 1,
            display,
            captured,
            target: None,
            invalidated: false,
        });
    });
}

fn dialog_invalidated(note: &NoteUi) -> bool {
    note.save_context
        .with(|slot| slot.as_ref().is_some_and(|context| context.invalidated))
}

fn no_tabs(note: &NoteUi) -> bool {
    note.session.with(|session| session.view().tabs.is_empty())
}

fn prompt_title(note: &NoteUi) -> String {
    note.view.get_untracked().prompt.expect("prompt").title
}

fn guard_summary() -> String {
    let dialog = make_note();
    let open = open_note(&dialog, false);
    arm_dialog(&dialog, open);
    dialog.close_active_tab();
    let dialog_blocked = dialog_invalidated(&dialog)
        && dialog.close_blocked.get_untracked().as_deref() == Some(CLOSE_SAVE_PENDING)
        && dialog.session.with(|session| session.active()) == ActiveView::Document(open);
    dialog.finish_first_save_dialog(1, Ok(Some(PathBuf::from("/tmp/late.md"))));
    let dialog_ok = dialog_blocked
        && dialog.save_phase.get_untracked() == SavePhase::Result
        && dialog.save_error.get_untracked().as_deref() == Some(SAVE_STATE_CHANGED_TEXT);

    let memory = make_note();
    open_note(&memory, false);
    memory.open_pending.set(true);
    memory.open_kind.set(Some(OpenKind::MemoryCopy));
    memory.open_phase.set(OpenPhase::DialogPending);
    memory.open_ticket.set(1);
    memory.close_active_tab();
    let memory_cancelled = !memory.open_pending.get_untracked()
        && memory.open_phase.get_untracked() == OpenPhase::Idle
        && no_tabs(&memory);
    memory.finish_open_pick(
        1,
        vec![PickedFile::new(
            "late.md",
            "text/markdown",
            ImageData::new(b"late".to_vec()),
        )],
    );
    let memory_ok =
        memory_cancelled && no_tabs(&memory) && memory.open_error.get_untracked().is_none();

    let disk = make_note();
    open_note(&disk, false);
    let cancel = CancelFlag::new();
    disk.open_pending.set(true);
    disk.open_kind.set(Some(OpenKind::DiskFile));
    disk.open_phase.set(OpenPhase::ReadingDisk);
    disk.open_ticket.set(2);
    disk.disk_open_cancel
        .with(|slot| *slot = Some(cancel.clone()));
    disk.close_active_tab();
    let disk_cancelled = cancel.is_cancelled()
        && !disk.open_pending.get_untracked()
        && disk.open_phase.get_untracked() == OpenPhase::Idle
        && disk.open_kind.get_untracked().is_none()
        && no_tabs(&disk);
    let target = SelectedFileTarget::new(OsString::from("/tmp/late.md")).expect("target");
    disk.finish_open_disk_read(2, Ok((2, target, SelectedFileReadOutcome::Missing)));
    let disk_ok = disk_cancelled && no_tabs(&disk) && disk.open_error.get_untracked().is_none();

    let prompt = make_note();
    let open = open_note(&prompt, true);
    let _ = prompt
        .session
        .with(|session| session.begin_close_tab(open))
        .expect("prompt");
    prompt.sync();
    let prompt_live = prompt.prompt_live_untracked();
    let title = prompt_title(&prompt);
    let token = prompt.view.get_untracked().prompt.expect("prompt").token;
    arm_dialog(&prompt, open);
    prompt.close_blocked.set(None);
    prompt.close_active_tab();
    prompt.close_active_tab();
    let prompt_token_stable = prompt.view.get_untracked().prompt.expect("prompt").token == token;
    let prompt_ok = prompt_live
        && !dialog_invalidated(&prompt)
        && prompt.close_blocked.get_untracked().is_none()
        && prompt_title(&prompt) == title
        && prompt_token_stable
        && prompt.session.with(|session| session.active()) == ActiveView::Document(open);

    let noop = make_note();
    open_note(&noop, false);
    noop.session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    noop.sync();
    noop.close_active_tab();
    let noop_ok = noop.close_requests.get_untracked() == 0
        && noop.session.with(|session| session.active()) == ActiveView::Page(Page::Home)
        && noop.session.with(|session| session.view().tabs.len()) == 1;

    let closed = make_note();
    open_note(&closed, false);
    closed.close_active_tab();
    let closed_ok = closed.close_requests.get_untracked() == 0
        && closed.session.with(|session| session.active()) == ActiveView::Page(Page::Home)
        && no_tabs(&closed);

    format!("{dialog_ok}|{memory_ok}|{disk_ok}|{prompt_ok}|{noop_ok}|{closed_ok}")
}

#[component]
fn GuardProbe() -> impl IntoElement {
    let summary = guard_summary();
    nsh_core::element::desktop::window()
        .id("ctrl-w-guard-probe")
        .title("Ctrl+W guard probe")
        .content(move || text(summary.clone()).test_id("ctrl-w-guard-probe"))
}

#[test]
fn shortcut_guards_dialog_pending_open_pending_and_prompt_live() -> Result<(), String> {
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
    app.wait_for("id:ctrl-w-guard-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:ctrl-w-guard-probe"))?
        .expect("probe node")
        .name;
    assert_eq!(name, "true|true|true|true|true|true");
    Ok(())
}

#[derive(Clone, Copy)]
enum PendingMode {
    KeyMemory,
    ButtonMemory,
    KeyDisk,
    ButtonDisk,
}

impl PendingMode {
    fn is_key(self) -> bool {
        matches!(self, Self::KeyMemory | Self::KeyDisk)
    }

    fn is_memory(self) -> bool {
        matches!(self, Self::KeyMemory | Self::ButtonMemory)
    }

    fn is_disk(self) -> bool {
        !self.is_memory()
    }
}

fn pending_note(mode: PendingMode) -> (NoteUi, Option<CancelFlag>) {
    let note = make_note();
    open_note(&note, false);
    note.open_pending.set(true);
    let mut cancel = None;
    if mode.is_memory() {
        note.open_kind.set(Some(OpenKind::MemoryCopy));
        note.open_phase.set(OpenPhase::DialogPending);
        note.open_ticket.set(1);
    } else {
        note.open_kind.set(Some(OpenKind::DiskFile));
        note.open_phase.set(OpenPhase::ReadingDisk);
        note.open_ticket.set(2);
        let flag = CancelFlag::new();
        note.disk_open_cancel
            .with(|slot| *slot = Some(flag.clone()));
        cancel = Some(flag);
    }
    (note, cancel)
}

fn pending_window(mode: PendingMode) -> impl IntoElement {
    let (note, cancel) = pending_note(mode);
    let via_key = mode.is_key();
    let memory = mode.is_memory();
    nsh_core::element::desktop::window()
        .id("ctrl-w-pending-probe")
        .title("Ctrl+W pending probe")
        .content(move || {
            if via_key {
                let win = nsh_core::element::desktop::current_window();
                bind_window(note, &win);
            }
            let cancel = cancel.clone();
            let state = move || {
                let view = note.view.get();
                let cancelled = cancel.as_ref().is_some_and(|flag| flag.is_cancelled());
                format!(
                    "{}|{}|{}|{}|{}|{}|{}|{}",
                    view.tabs.len(),
                    view.active == ActiveView::Page(Page::Home),
                    note.open_pending.get(),
                    note.open_phase.get() == OpenPhase::Idle,
                    note.open_kind.get().is_none(),
                    cancelled,
                    note.open_error.get().is_some(),
                    note.close_requests.get(),
                )
            };
            view()
                .flex_col()
                .child(tab_strip(note))
                .child(text(state).test_id("ctrl-w-pending-state"))
                .child(
                    button()
                        .test_id("ctrl-w-pending-late")
                        .on_press(move || {
                            if memory {
                                note.finish_open_pick(
                                    1,
                                    vec![PickedFile::new(
                                        "late.md",
                                        "text/markdown",
                                        ImageData::new(b"late".to_vec()),
                                    )],
                                );
                            } else {
                                let target =
                                    SelectedFileTarget::new(OsString::from("/tmp/late.md"))
                                        .expect("target");
                                note.finish_open_disk_read(
                                    2,
                                    Ok((2, target, SelectedFileReadOutcome::Missing)),
                                );
                            }
                        })
                        .child(text("late")),
                )
        })
}

#[component]
fn KeyMemoryPendingProbe() -> impl IntoElement {
    pending_window(PendingMode::KeyMemory)
}

#[component]
fn ButtonMemoryPendingProbe() -> impl IntoElement {
    pending_window(PendingMode::ButtonMemory)
}

#[component]
fn KeyDiskPendingProbe() -> impl IntoElement {
    pending_window(PendingMode::KeyDisk)
}

#[component]
fn ButtonDiskPendingProbe() -> impl IntoElement {
    pending_window(PendingMode::ButtonDisk)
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

fn probe_text(app: &Headless, selector: &str) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some(selector))?
        .expect("probe node")
        .name)
}

fn wait_probe_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if probe_text(app, selector)? == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} == {expected:?}; got {:?}",
                probe_text(app, selector)?
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn pending_root(mode: PendingMode) -> Root {
    match mode {
        PendingMode::KeyMemory => Root::of::<KeyMemoryPendingProbe>(),
        PendingMode::ButtonMemory => Root::of::<ButtonMemoryPendingProbe>(),
        PendingMode::KeyDisk => Root::of::<KeyDiskPendingProbe>(),
        PendingMode::ButtonDisk => Root::of::<ButtonDiskPendingProbe>(),
    }
}

#[test]
fn active_document_open_pending_memory_disk_key_and_button_match_in_headless() -> Result<(), String>
{
    let modes = [
        PendingMode::KeyMemory,
        PendingMode::ButtonMemory,
        PendingMode::KeyDisk,
        PendingMode::ButtonDisk,
    ];
    let mut finals = Vec::new();
    for mode in modes {
        let mut app = start_probe(pending_root(mode))?;
        app.wait_for("id:ctrl-w-pending-state")?;
        wait_probe_text(
            &mut app,
            "id:ctrl-w-pending-state",
            "1|false|true|false|false|false|false|0",
        )?;
        if mode.is_key() {
            app.press_key("mod+w")?;
        } else {
            app.press("id:note-tab-close-1")?;
        }
        let expected = format!("0|true|false|true|true|{}|false|0", mode.is_disk());
        wait_probe_text(&mut app, "id:ctrl-w-pending-state", &expected)?;
        app.press("id:ctrl-w-pending-late")?;
        wait_probe_text(&mut app, "id:ctrl-w-pending-state", &expected)?;
        finals.push((
            mode.is_memory(),
            mode.is_key(),
            probe_text(&app, "id:ctrl-w-pending-state")?,
        ));
    }
    for memory in [true, false] {
        let key = finals
            .iter()
            .find(|(m, key, _)| *m == memory && *key)
            .expect("key result")
            .2
            .clone();
        let button = finals
            .iter()
            .find(|(m, key, _)| *m == memory && !*key)
            .expect("button result")
            .2
            .clone();
        assert_eq!(key, button);
    }
    Ok(())
}

#[component]
fn KeyDialogPendingProbe() -> impl IntoElement {
    let note = make_note();
    let open = open_note(&note, false);
    arm_dialog(&note, open);
    nsh_core::element::desktop::window()
        .id("ctrl-w-dialog-probe")
        .title("Ctrl+W dialog probe")
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            bind_window(note, &win);
            let state = move || {
                let invalidated = dialog_invalidated(&note);
                format!(
                    "{}|{}|{}|{}|{}",
                    invalidated,
                    note.close_blocked.get().is_some(),
                    note.view.get().active_doc.is_some(),
                    note.save_phase.get() == SavePhase::Result,
                    note.save_error.get_untracked().as_deref() == Some(SAVE_STATE_CHANGED_TEXT),
                )
            };
            view()
                .child(text(state).test_id("ctrl-w-dialog-state"))
                .child(
                    button()
                        .test_id("ctrl-w-dialog-late")
                        .on_press(move || {
                            note.finish_first_save_dialog(
                                1,
                                Ok(Some(PathBuf::from("/tmp/late.md"))),
                            );
                        })
                        .child(text("late")),
                )
        })
}

#[test]
fn dialog_pending_private_probe_key_path_blocks_and_late_answer_invalidates() -> Result<(), String>
{
    let mut app = start_probe(Root::of::<KeyDialogPendingProbe>())?;
    app.wait_for("id:ctrl-w-dialog-state")?;
    wait_probe_text(
        &mut app,
        "id:ctrl-w-dialog-state",
        "false|false|true|false|false",
    )?;
    app.press_key("mod+w")?;
    wait_probe_text(
        &mut app,
        "id:ctrl-w-dialog-state",
        "true|true|true|false|false",
    )?;
    app.press("id:ctrl-w-dialog-late")?;
    wait_probe_text(
        &mut app,
        "id:ctrl-w-dialog-state",
        "false|false|true|true|true",
    )?;
    Ok(())
}

fn settings_escape_dispatch_closes(note: NoteUi) -> bool {
    let closed = std::cell::Cell::new(false);
    dispatch_escape(note, true, || closed.set(true));
    closed.get()
}

fn settings_escape_is_guarded(note: NoteUi) -> bool {
    !note.settings_escape_ready() && !settings_escape_dispatch_closes(note)
}

fn settings_escape_guard_results() -> String {
    let mut rows: Vec<(&str, bool)> = Vec::new();

    let baseline = make_note();
    rows.push((
        "baseline",
        baseline.settings_escape_ready() && settings_escape_dispatch_closes(baseline),
    ));

    let search_open = make_note();
    search_open.search_open.set(true);
    rows.push(("search_open", settings_escape_is_guarded(search_open)));

    let search_composing = make_note();
    search_composing.search_composing.set(true);
    rows.push((
        "search_composing",
        settings_escape_is_guarded(search_composing),
    ));

    let palette_open = make_note();
    palette_open.palette_open.set(true);
    rows.push(("palette_open", settings_escape_is_guarded(palette_open)));

    let palette_composing = make_note();
    palette_composing.palette_composing.set(true);
    rows.push((
        "palette_composing",
        settings_escape_is_guarded(palette_composing),
    ));

    let rename = make_note();
    let open = open_note(&rename, false);
    rename.navigate_page(Page::Home);
    rename.rename_composing.set(true);
    rows.push(("rename_composing", settings_escape_is_guarded(rename)));
    rename.rename_composing.set(false);
    rename.rename_open.set(Some(open));
    rows.push(("rename_open", settings_escape_is_guarded(rename)));

    let pending = make_note();
    open_note(&pending, false);
    let mut view = pending.view.get_untracked();
    view.active = ActiveView::Page(Page::Home);
    view.active_doc.as_mut().expect("doc").input_pending = true;
    pending.view.set(view);
    rows.push(("input_pending", settings_escape_is_guarded(pending)));

    let trash_delete = make_note();
    trash_delete
        .trash_confirm_delete
        .set(Some("note.md".to_owned()));
    rows.push((
        "trash_confirm_delete",
        settings_escape_is_guarded(trash_delete),
    ));

    let trash_move = make_note();
    let open = open_note(&trash_move, false);
    let revision = trash_move
        .view
        .get_untracked()
        .active_doc
        .expect("doc")
        .revision;
    trash_move.navigate_page(Page::Home);
    trash_move
        .trash_confirm_move
        .set(Some(crate::note::TrashTarget {
            open,
            target: SelectedFileTarget::new(OsString::from("/tmp/nko-escape-trash.md"))
                .expect("target"),
            display_name: "note.md".to_owned(),
            dirty: false,
            revision,
        }));
    rows.push(("trash_confirm_move", settings_escape_is_guarded(trash_move)));

    let trash_reserved = make_note();
    let open = open_note(&trash_reserved, false);
    let revision = trash_reserved
        .view
        .get_untracked()
        .active_doc
        .expect("doc")
        .revision;
    trash_reserved.navigate_page(Page::Home);
    trash_reserved
        .trash_reservations
        .set(vec![crate::note::TrashReservation {
            open,
            revision,
            generation: 1,
            discard: false,
            display_name: "note.md".to_owned(),
        }]);
    rows.push((
        "trash_reservation",
        settings_escape_is_guarded(trash_reserved),
    ));

    let trash_busy = make_note();
    trash_busy.trash_loading.set(true);
    rows.push(("trash_busy", settings_escape_is_guarded(trash_busy)));

    let history_restore = make_note();
    history_restore.history_restore_pending.set(true);
    rows.push((
        "history_restore_pending",
        settings_escape_is_guarded(history_restore),
    ));

    let save_pending = make_note();
    save_pending.save_phase.set(SavePhase::DialogPending);
    rows.push(("save_pending", settings_escape_is_guarded(save_pending)));

    let open_pending = make_note();
    open_pending.open_pending.set(true);
    rows.push(("open_pending", settings_escape_is_guarded(open_pending)));

    let copy_pending = make_note();
    copy_pending
        .save_copy_phase
        .set(crate::note::SaveCopyPhase::DialogPending);
    rows.push((
        "save_copy_pending",
        settings_escape_is_guarded(copy_pending),
    ));

    // History keeps precedence over Settings while its own guard is open.
    let history = make_note();
    history.history_open.set(true);
    let history_closed_settings = std::cell::Cell::new(false);
    dispatch_escape(history, true, || history_closed_settings.set(true));
    rows.push((
        "history_before_settings",
        !history_closed_settings.get() && !history.history_open.get_untracked(),
    ));

    rows.into_iter()
        .map(|(name, ok)| format!("{name}={ok}"))
        .collect::<Vec<_>>()
        .join(",")
}

#[component]
fn SettingsEscapeGuardProbe() -> impl IntoElement {
    let status = signal(String::new());
    nsh_core::element::desktop::window()
        .id("settings-escape-guard-probe")
        .title("Settings escape guard probe")
        .content(move || {
            view()
                .child(
                    button()
                        .test_id("settings-escape-guard-run")
                        .on_press(move || status.set(settings_escape_guard_results()))
                        .child(text("run")),
                )
                .child(text(move || status.get()).test_id("settings-escape-guard-state"))
        })
}

#[test]
fn settings_escape_dispatcher_blocks_owner_and_pending_states() -> Result<(), String> {
    // Helper-only: Settings can only open on Home, where an open Settings
    // panel blocks search/palette; these owners cannot coexist through app_root.
    let mut app = start_probe(Root::of::<SettingsEscapeGuardProbe>())?;
    app.wait_for("id:settings-escape-guard-run")?;
    app.press("id:settings-escape-guard-run")?;
    wait_probe_text(
        &mut app,
        "id:settings-escape-guard-state",
        "baseline=true,search_open=true,search_composing=true,palette_open=true,\
palette_composing=true,rename_composing=true,rename_open=true,input_pending=true,\
trash_confirm_delete=true,trash_confirm_move=true,trash_reservation=true,trash_busy=true,\
history_restore_pending=true,save_pending=true,open_pending=true,save_copy_pending=true,\
history_before_settings=true",
    )?;
    Ok(())
}
