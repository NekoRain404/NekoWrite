use super::*;
use crate::note::{NoteFilePorts, NoteKind, NoteSeed, NoteUi};
use crate::route::HOME_ROUTE_ID;
use crate::startup_migration::{
    unavailable_existing_file_port as existing, unavailable_selected_file_port as selected,
    unavailable_selected_file_read_port as read,
};
use nekooffice_docs::Page;
use nsh_base::button;
use nsh_core::element::Root;
use nsh_core::element::input;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;
use std::sync::atomic::Ordering;

fn make_note() -> NoteUi {
    make_note_with_panel(signal(false))
}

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

#[component]
fn StaleSelectionProbe() -> impl IntoElement {
    let note = make_note();
    note.new_note(NoteKind::Md);
    note.open_palette_shortcut();
    note.palette_query_changed("tab");
    let before = note.palette_selected.get_untracked();
    note.session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    note.sync();
    note.activate_palette_submit();
    let summary = format!(
        "{}|{}|{}|{}|{}",
        before == Some(NoteCommandId::CloseTab),
        note.palette_open.get_untracked(),
        note.palette_notice.get_untracked() == Some(super::copy::STALE_NOTICE),
        note.palette_selected.get_untracked() == Some(NoteCommandId::SearchTabs),
        note.view.get_untracked().active == ActiveView::Page(Page::Home)
            && note.view.get_untracked().tabs.len() == 1
            && !note.search_open.get_untracked()
    );
    nsh_core::element::desktop::window()
        .id("palette-stale-probe")
        .title("Palette stale probe")
        .content(move || text(summary.clone()).test_id("palette-stale-state"))
}

#[component]
fn StaleSaveProbe() -> impl IntoElement {
    let note = make_note();
    note.new_note(NoteKind::Md);
    note.open_palette_shortcut();
    note.move_palette_selection(1);
    let selected_save = note.palette_selected.get_untracked() == Some(NoteCommandId::Save);
    let generation = note.palette_generation.get_untracked();
    note.save_phase.set(SavePhase::DialogPending);
    note.save_ticket.set(Some(99));
    let available_save =
        super::super::note_commands::command_available_untracked(&note, NoteCommandId::Save);
    note.activate_palette_item(NoteCommandId::Save, generation);
    let summary = format!(
        "{}|{}|{}|{}|{}|{}",
        selected_save,
        !available_save,
        note.palette_open.get_untracked(),
        note.palette_notice.get_untracked() == Some(super::copy::STALE_NOTICE),
        note.palette_selected.get_untracked() == Some(NoteCommandId::CloseTab),
        note.save_ticket.get_untracked() == Some(99)
            && note.save_phase.get_untracked() == SavePhase::DialogPending
    );
    nsh_core::element::desktop::window()
        .id("palette-save-stale-probe")
        .title("Palette save stale probe")
        .content(move || text(summary.clone()).test_id("palette-save-stale-state"))
}

#[component]
fn ExecuteGenerationProbe() -> impl IntoElement {
    let note = make_note();
    note.open_palette_shortcut();
    let old_generation = note.palette_generation.get_untracked();
    note.activate_palette_submit();
    let first = note.view.get_untracked().tabs.len();
    let executing_reset = !note.palette_executing.get_untracked();
    note.open_palette_shortcut();
    let new_generation = note.palette_generation.get_untracked();
    note.activate_palette_item(NoteCommandId::NewMd, old_generation);
    let stale_rejected =
        note.view.get_untracked().tabs.len() == first && note.palette_open.get_untracked();
    note.activate_palette_item(NoteCommandId::NewMd, new_generation);
    let summary = format!(
        "{}|{}|{}|{}|{}",
        first == 1,
        executing_reset,
        new_generation != old_generation,
        stale_rejected,
        note.view.get_untracked().tabs.len() == 2 && !note.palette_open.get_untracked()
    );
    nsh_core::element::desktop::window()
        .id("palette-generation-probe")
        .title("Palette generation probe")
        .content(move || text(summary.clone()).test_id("palette-generation-state"))
}

fn flags(note: &NoteUi) -> String {
    NoteCommandId::ALL
        .into_iter()
        .map(|id| {
            if super::super::note_commands::command_available_untracked(note, id) {
                '1'
            } else {
                '0'
            }
        })
        .collect()
}

fn doc_note() -> NoteUi {
    let note = make_note();
    note.new_note(NoteKind::Md);
    note
}

#[component]
fn AvailabilityMatrixProbe() -> impl IntoElement {
    let mut rows = Vec::new();

    rows.push(flags(&doc_note()));

    let clean = doc_note();
    let mut view = clean.view.get_untracked();
    let doc = view.active_doc.as_mut().expect("doc");
    doc.target_bound = true;
    doc.baseline_available = true;
    doc.dirty = false;
    clean.view.set(view);
    rows.push(flags(&clean));

    let dirty = doc_note();
    let mut view = dirty.view.get_untracked();
    let doc = view.active_doc.as_mut().expect("doc");
    doc.target_bound = true;
    doc.baseline_available = true;
    doc.dirty = true;
    dirty.view.set(view);
    rows.push(flags(&dirty));

    let no_baseline = doc_note();
    let mut view = no_baseline.view.get_untracked();
    let doc = view.active_doc.as_mut().expect("doc");
    doc.target_bound = true;
    doc.baseline_available = false;
    doc.dirty = true;
    no_baseline.view.set(view);
    rows.push(flags(&no_baseline));

    let reconciling = doc_note();
    let mut view = reconciling.view.get_untracked();
    let doc = view.active_doc.as_mut().expect("doc");
    doc.target_bound = true;
    doc.baseline_available = true;
    doc.dirty = true;
    doc.reconciling = true;
    reconciling.view.set(view);
    rows.push(flags(&reconciling));

    let lease = doc_note();
    lease
        .file_lease
        .with(|lease| lease.store(true, Ordering::SeqCst));
    lease
        .file_lease_epoch
        .update(|epoch| *epoch = epoch.wrapping_add(1));
    rows.push(flags(&lease));

    let ime = doc_note();
    let mut view = ime.view.get_untracked();
    view.active_doc.as_mut().expect("doc").input_pending = true;
    ime.view.set(view);
    rows.push(flags(&ime));

    let saving = doc_note();
    saving.save_phase.set(SavePhase::DialogPending);
    rows.push(flags(&saving));

    let copying = doc_note();
    copying
        .save_copy_phase
        .set(super::super::save_copy::SaveCopyPhase::WorkerRunning);
    rows.push(flags(&copying));

    let opening = doc_note();
    opening.open_pending.set(true);
    rows.push(flags(&opening));

    let home_panel = doc_note();
    home_panel
        .session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    home_panel.sync();
    home_panel.panel_open.set(true);
    rows.push(flags(&home_panel));

    let hidden_panel = doc_note();
    hidden_panel.panel_open.set(true);
    rows.push(flags(&hidden_panel));

    let renaming = doc_note();
    let open = renaming.view.get_untracked().active_doc.expect("doc").open;
    renaming.rename_open.set(Some(open));
    rows.push(flags(&renaming));

    let prompt = doc_note();
    let open = prompt.view.get_untracked().active_doc.expect("doc").open;
    let generation = prompt
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    prompt
        .session
        .with(|session| session.edit_from_editor(open, generation, None, "dirty"))
        .expect("edit");
    prompt.sync();
    let _ = prompt.session.with(|session| session.begin_close_tab(open));
    prompt.sync();
    rows.push(flags(&prompt));

    let home_empty = make_note();
    rows.push(flags(&home_empty));

    let home_background = doc_note();
    home_background
        .session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    home_background.sync();
    rows.push(flags(&home_background));

    let summary = rows.join(";");
    nsh_core::element::desktop::window()
        .id("palette-availability-probe")
        .title("Palette availability probe")
        .content(move || text(summary.clone()).test_id("palette-availability-state"))
}

#[component]
fn EmptyPaletteProbe() -> impl IntoElement {
    let panel = signal(false);
    let note = make_note_with_panel(panel);
    note.open_palette_shortcut();
    panel.set(true);
    nsh_core::element::desktop::window()
        .id("palette-empty-probe")
        .title("Palette empty probe")
        .content(move || crate::note::command_palette(note))
}

#[component]
fn TabRefCleanupProbe() -> impl IntoElement {
    let note = make_note();
    for _ in 0..4 {
        note.new_note(NoteKind::Md);
    }
    let count = signal(String::new());
    nsh_core::element::desktop::window()
        .id("tab-ref-probe")
        .title("Tab ref cleanup probe")
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            crate::note::bind_window(note, &win);
            let read_note = note;
            let close_note = note;
            view()
                .test_id("tab-ref-probe-root")
                .flex_col()
                .child(crate::note::tab_strip(note))
                .child(
                    button()
                        .test_id("tab-ref-read")
                        .on_press(move || {
                            let len = read_note.tab_refs.with(|refs| refs.len());
                            count.set(len.to_string());
                        })
                        .child(text("read")),
                )
                .child(
                    button()
                        .test_id("tab-ref-close")
                        .on_press(move || close_note.close_active_tab())
                        .child(text("close")),
                )
                .child(text(move || count.get()).test_id("tab-ref-count"))
        })
}

#[component]
fn StaleFocusProbe() -> impl IntoElement {
    let note = make_note();
    note.new_note(NoteKind::Md);
    let run_note = note;
    nsh_core::element::desktop::window()
        .id("palette-stale-focus-probe")
        .title("Palette stale focus probe")
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            crate::note::bind_window(note, &win);
            view()
                .test_id("palette-stale-focus-root")
                .flex_col()
                .child(
                    input()
                        .test_id("stale-focus-editor")
                        .element_ref(&note.editor_ref)
                        .value(move || note.editor_text.get()),
                )
                .child(
                    button()
                        .test_id("palette-stale-focus-run")
                        .on_press(move || {
                            run_note.open_palette_shortcut();
                            run_note.activate_palette_submit();
                            run_note.open_palette_shortcut();
                        })
                        .child(text("run")),
                )
                .child(when(
                    move || note.palette_open.get(),
                    move || crate::note::command_palette(note),
                ))
        })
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

fn run_probe<C: nsh_core::element::Component>(selector: &str) -> Result<String, String>
where
    C::Props: Default,
{
    let app = start_probe::<C>(selector)?;
    Ok(app
        .screen()
        .accessibility(Some(selector))?
        .expect("probe node")
        .name)
}

fn probe_text(app: &Headless, selector: &str) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some(selector))?
        .expect("probe node")
        .name)
}

#[test]
fn stale_selection_repairs_to_survivor_without_executing_neighbour() -> Result<(), String> {
    let summary = run_probe::<StaleSelectionProbe>("id:palette-stale-state")?;
    assert_eq!(summary, "true|true|true|true|true");
    Ok(())
}

#[test]
fn save_phase_change_before_execute_rejects_and_repairs() -> Result<(), String> {
    let summary = run_probe::<StaleSaveProbe>("id:palette-save-stale-state")?;
    assert_eq!(summary, "true|true|true|true|true|true");
    Ok(())
}

#[test]
fn duplicate_and_old_generation_clicks_execute_only_current_commands() -> Result<(), String> {
    let summary = run_probe::<ExecuteGenerationProbe>("id:palette-generation-state")?;
    assert_eq!(summary, "true|true|true|true|true");
    Ok(())
}

#[test]
fn empty_copy_appears_when_every_command_is_unavailable() -> Result<(), String> {
    let summary = run_probe::<EmptyPaletteProbe>("id:command-palette-empty")?;
    assert_eq!(summary, "No commands are available right now.");
    Ok(())
}

#[test]
fn availability_matrix_covers_modal_save_and_page_states() -> Result<(), String> {
    let summary = run_probe::<AvailabilityMatrixProbe>("id:palette-availability-state")?;
    assert_eq!(
        summary,
        "1111;1011;1111;1011;1011;1011;0010;0010;0010;0010;0000;1111;0110;0000;1000;1001"
    );
    Ok(())
}

#[test]
fn tab_refs_are_pruned_when_tabs_close() -> Result<(), String> {
    let mut app = start_probe::<TabRefCleanupProbe>("id:tab-ref-probe-root")?;
    app.press("id:tab-ref-read")?;
    assert_eq!(probe_text(&app, "id:tab-ref-count")?, "4");
    for _ in 0..3 {
        app.press("id:tab-ref-close")?;
    }
    app.press("id:tab-ref-read")?;
    assert_eq!(probe_text(&app, "id:tab-ref-count")?, "1");
    app.press("id:tab-ref-close")?;
    app.press("id:tab-ref-read")?;
    assert_eq!(probe_text(&app, "id:tab-ref-count")?, "0");
    Ok(())
}

#[test]
fn stale_after_render_focus_does_not_steal_reopened_palette_input() -> Result<(), String> {
    let mut app = start_probe::<StaleFocusProbe>("id:palette-stale-focus-root")?;
    app.press("id:palette-stale-focus-run")?;
    app.wait_for("id:command-palette")?;
    app.press_key("q")?;
    assert_eq!(
        app.screen().input_field_text("id:command-palette-input")?,
        Some("q")
    );
    Ok(())
}
