use std::ffi::OsString;

use nekooffice_docs::{ActiveView, CloseDecision, CloseProgress, OpenId, Page, PromptToken};
use nekooffice_platform::SelectedFileTarget;
use nsh_core::element::Root;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use super::copy::{self, PromptChoice, PromptTitle};
use super::escape;
use crate::note::note_escape::{EscapeOwners, escape_higher_owner_active};
use crate::note::{
    NoteFilePorts, NoteKind, NoteSeed, NoteUi, SaveCopyPhase, SavePhase, TrashReservation,
    TrashTarget,
};
use crate::route::HOME_ROUTE_ID;
use crate::startup_migration::{
    unavailable_existing_file_port as existing, unavailable_selected_file_port as selected,
    unavailable_selected_file_read_port as read,
};

const CANCELLED: &str = "Close cancelled — changes kept in memory.";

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

fn open_note(note: &NoteUi, body: &str) -> OpenId {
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
    open
}

fn begin_tab_prompt(note: &NoteUi, open: OpenId) -> PromptToken {
    let progress = note
        .session
        .with(|session| session.begin_close_tab(open))
        .expect("close tab");
    let CloseProgress::Prompt(prompt) = progress else {
        panic!("expected prompt, got {progress:?}");
    };
    note.sync();
    prompt.token
}

fn begin_window_prompt(note: &NoteUi) -> PromptToken {
    let progress = note
        .session
        .with(|session| session.begin_close_window())
        .expect("close window");
    let CloseProgress::Prompt(prompt) = progress else {
        panic!("expected window prompt, got {progress:?}");
    };
    note.sync();
    prompt.token
}

fn current(note: &NoteUi) -> Option<(PromptToken, OpenId, bool)> {
    note.session.with(|session| session.current_prompt())
}

fn revision(note: &NoteUi, open: OpenId) -> nekooffice_docs::Revision {
    note.session
        .with(|session| session.workspace.snapshot(open))
        .expect("snapshot")
        .revision
}

fn trash_target(note: &NoteUi, open: OpenId) -> TrashTarget {
    TrashTarget {
        open,
        target: SelectedFileTarget::new(OsString::from("/tmp/nko-escape-trash.md"))
            .expect("target"),
        display_name: "note.md".to_owned(),
        dirty: true,
        revision: revision(note, open),
    }
}

fn baseline_allowed() -> bool {
    let note = make_note();
    let open = open_note(&note, "body");
    let token = begin_tab_prompt(&note, open);
    let captured = current(&note) == Some((token, open, false));
    let consumed = escape::handle_escape(note);
    captured
        && consumed
        && current(&note).is_none()
        && note.status.get_untracked().as_deref() == Some(CANCELLED)
        && !note.close_stale.get_untracked()
        && note.session.with(|session| session.view().tabs.len()) == 1
}

fn blocked_owner_ok(set: impl Fn(&NoteUi, OpenId), clear: impl Fn(&NoteUi, OpenId)) -> bool {
    let note = make_note();
    let open = open_note(&note, "body");
    let token = begin_tab_prompt(&note, open);
    set(&note, open);
    let blocked = escape::handle_escape(note)
        && current(&note).map(|(token, _, _)| token) == Some(token)
        && !note.close_stale.get_untracked()
        && note.status.get_untracked().is_none();
    clear(&note, open);
    let cancelled = escape::handle_escape(note)
        && current(&note).is_none()
        && note.status.get_untracked().as_deref() == Some(CANCELLED)
        && note.session.with(|session| session.view().tabs.len()) == 1;
    blocked && cancelled
}

fn guard_matrix_summary() -> String {
    let mut rows: Vec<(&str, bool)> = vec![("baseline", baseline_allowed())];
    rows.push((
        "search_open",
        blocked_owner_ok(
            |note, _| note.search_open.set(true),
            |note, _| note.search_open.set(false),
        ),
    ));
    rows.push((
        "search_composing",
        blocked_owner_ok(
            |note, _| note.search_composing.set(true),
            |note, _| note.search_composing.set(false),
        ),
    ));
    rows.push((
        "palette_open",
        blocked_owner_ok(
            |note, _| note.palette_open.set(true),
            |note, _| note.palette_open.set(false),
        ),
    ));
    rows.push((
        "palette_composing",
        blocked_owner_ok(
            |note, _| note.palette_composing.set(true),
            |note, _| note.palette_composing.set(false),
        ),
    ));
    rows.push((
        "rename_open",
        blocked_owner_ok(
            |note, open| note.rename_open.set(Some(open)),
            |note, _| note.rename_open.set(None),
        ),
    ));
    rows.push((
        "rename_composing",
        blocked_owner_ok(
            |note, _| note.rename_composing.set(true),
            |note, _| note.rename_composing.set(false),
        ),
    ));
    for (name, phase) in [
        ("save_dialog", SavePhase::DialogPending),
        ("save_running", SavePhase::WorkerRunning),
    ] {
        rows.push((
            name,
            blocked_owner_ok(
                |note, _| note.save_phase.set(phase),
                |note, _| note.save_phase.set(SavePhase::Idle),
            ),
        ));
    }
    for (name, phase) in [
        ("save_copy_dialog", SaveCopyPhase::DialogPending),
        ("save_copy_running", SaveCopyPhase::WorkerRunning),
    ] {
        rows.push((
            name,
            blocked_owner_ok(
                |note, _| note.save_copy_phase.set(phase),
                |note, _| note.save_copy_phase.set(SaveCopyPhase::Idle),
            ),
        ));
    }
    rows.push((
        "open_pending",
        blocked_owner_ok(
            |note, _| note.open_pending.set(true),
            |note, _| note.open_pending.set(false),
        ),
    ));
    rows.push((
        "history_open",
        blocked_owner_ok(
            |note, _| note.history_open.set(true),
            |note, _| note.history_open.set(false),
        ),
    ));
    rows.push((
        "history_restore_pending",
        blocked_owner_ok(
            |note, _| note.history_restore_pending.set(true),
            |note, _| note.history_restore_pending.set(false),
        ),
    ));
    rows.push((
        "trash_confirm_delete",
        blocked_owner_ok(
            |note, _| note.trash_confirm_delete.set(Some("note.md".to_owned())),
            |note, _| note.trash_confirm_delete.set(None),
        ),
    ));
    rows.push((
        "trash_confirm_move",
        blocked_owner_ok(
            |note, open| note.trash_confirm_move.set(Some(trash_target(note, open))),
            |note, _| note.trash_confirm_move.set(None),
        ),
    ));
    rows.push((
        "trash_dirty",
        blocked_owner_ok(
            |note, open| note.trash_dirty.set(Some(trash_target(note, open))),
            |note, _| note.trash_dirty.set(None),
        ),
    ));
    rows.push((
        "trash_reservation",
        blocked_owner_ok(
            |note, open| {
                note.trash_reservations.set(vec![TrashReservation {
                    open,
                    revision: revision(note, open),
                    generation: 1,
                    discard: false,
                    display_name: "note.md".to_owned(),
                }]);
            },
            |note, _| note.trash_reservations.set(Vec::new()),
        ),
    ));
    rows.push((
        "trash_loading",
        blocked_owner_ok(
            |note, _| note.trash_loading.set(true),
            |note, _| note.trash_loading.set(false),
        ),
    ));
    rows.push((
        "trash_working",
        blocked_owner_ok(
            |note, _| note.trash_working.set(true),
            |note, _| note.trash_working.set(false),
        ),
    ));
    rows.into_iter()
        .map(|(name, ok)| format!("{name}={ok}"))
        .collect::<Vec<_>>()
        .join(",")
}

#[component]
fn GuardMatrixProbe() -> impl IntoElement {
    let summary = guard_matrix_summary();
    nsh_core::element::desktop::window()
        .id("close-prompt-escape-guard-probe")
        .title("Close prompt Escape guard probe")
        .content(move || text(summary.clone()).test_id("close-prompt-escape-guard-probe"))
}

#[test]
fn pure_higher_owner_predicate_covers_every_owner_without_home_or_prompt_flags() {
    assert!(!escape_higher_owner_active(EscapeOwners::default()));
    macro_rules! each_owner {
        ($($field:ident),+ $(,)?) => {
            $({
                let mut owners = EscapeOwners::default();
                owners.$field = true;
                assert!(
                    escape_higher_owner_active(owners),
                    concat!(stringify!($field), " must keep Escape away from a prompt")
                );
            })+
        };
    }
    each_owner!(
        search_open,
        search_composing,
        palette_open,
        palette_composing,
        rename_open,
        rename_composing,
        any_tab_input_pending,
        save_pending,
        save_copy_pending,
        open_pending,
        history_open,
        history_restore_pending,
        trash_confirm_move,
        trash_confirm_delete,
        trash_dirty,
        trash_reservation_active,
        trash_panel_busy,
    );
}

#[test]
fn escape_prompt_guard_matrix_blocks_each_owner_then_allows_cancel() -> Result<(), String> {
    let summary = run_probe::<GuardMatrixProbe>("id:close-prompt-escape-guard-probe")?;
    assert!(
        !summary.contains("=false"),
        "Escape owner matrix failed: {summary}"
    );
    assert!(summary.starts_with("baseline=true,"));
    Ok(())
}

fn input_pending_summary() -> String {
    // Prompt for a background tab + composition pending on the active tab.
    let background = make_note();
    let first = open_note(&background, "one");
    let second = open_note(&background, "two");
    let token = begin_tab_prompt(&background, first);
    let input = background
        .session
        .with(|session| session.workspace.begin_input(second))
        .expect("background input");
    background.sync();
    let bg_blocked = escape::handle_escape(background)
        && current(&background).map(|(token, _, _)| token) == Some(token)
        && background.status.get_untracked().is_none();
    let cleared = background
        .session
        .with(|session| session.workspace.cancel_input(second, input));
    background.sync();
    let bg_cancelled = cleared
        && escape::handle_escape(background)
        && current(&background).is_none()
        && background.status.get_untracked().as_deref() == Some(CANCELLED)
        && background.session.with(|session| session.view().tabs.len()) == 2
        && background.session.with(|session| session.active()) == ActiveView::Document(second)
        && background
            .session
            .with(|session| session.view().active_doc.map(|doc| doc.body))
            .as_deref()
            == Some("two");

    // Home has no active document; a window prompt still sees the dirty target's
    // pending composition in the all-tabs scan.
    let home = make_note();
    let open = open_note(&home, "home");
    home.session
        .with(|session| session.show_page(Page::Home))
        .expect("home");
    home.sync();
    let token = begin_window_prompt(&home);
    let window_prompt = current(&home).map(|(_, _, window)| window) == Some(true)
        && home.session.with(|session| session.active()) == ActiveView::Page(Page::Home);
    let input = home
        .session
        .with(|session| session.workspace.begin_input(open))
        .expect("target input");
    home.sync();
    let home_blocked = escape::handle_escape(home)
        && current(&home).map(|(token, _, _)| token) == Some(token)
        && home.status.get_untracked().is_none();
    let cleared = home
        .session
        .with(|session| session.workspace.cancel_input(open, input));
    home.sync();
    let home_cancelled = cleared
        && escape::handle_escape(home)
        && current(&home).is_none()
        && home.status.get_untracked().as_deref() == Some(CANCELLED)
        && home.session.with(|session| session.view().tabs.len()) == 1
        && home.session.with(|session| session.active()) == ActiveView::Page(Page::Home);
    format!(
        "bg_blocked={bg_blocked},bg_cancelled={bg_cancelled},window_prompt={window_prompt},home_blocked={home_blocked},home_cancelled={home_cancelled}"
    )
}

#[component]
fn InputPendingProbe() -> impl IntoElement {
    let summary = input_pending_summary();
    nsh_core::element::desktop::window()
        .id("close-prompt-input-probe")
        .title("Close prompt input probe")
        .content(move || text(summary.clone()).test_id("close-prompt-input-probe"))
}

#[test]
fn every_tab_input_pending_blocks_escape_even_with_background_or_home_prompt() -> Result<(), String>
{
    let summary = run_probe::<InputPendingProbe>("id:close-prompt-input-probe")?;
    assert!(
        !summary.contains("=false"),
        "all-tab input guard failed: {summary}"
    );
    Ok(())
}

fn background_summary() -> String {
    let note = make_note();
    let first = open_note(&note, "one");
    let second = open_note(&note, "two");
    let token = begin_tab_prompt(&note, first);
    let captured = current(&note) == Some((token, first, false));
    let consumed = escape::handle_escape(note);
    let cancelled = current(&note).is_none()
        && note.status.get_untracked().as_deref() == Some(CANCELLED)
        && note.session.with(|session| session.view().tabs.len()) == 2
        && note.session.with(|session| session.active()) == ActiveView::Document(second)
        && note
            .session
            .with(|session| session.view().active_doc.map(|doc| doc.body))
            .as_deref()
            == Some("two");
    format!("{captured}|{consumed}|{cancelled}")
}

#[component]
fn BackgroundPromptProbe() -> impl IntoElement {
    let summary = background_summary();
    nsh_core::element::desktop::window()
        .id("close-prompt-background-probe")
        .title("Close prompt background probe")
        .content(move || text(summary.clone()).test_id("close-prompt-background-probe"))
}

#[test]
fn background_prompt_captures_session_target_and_cancels_without_closing_other_tab()
-> Result<(), String> {
    let summary = run_probe::<BackgroundPromptProbe>("id:close-prompt-background-probe")?;
    assert_eq!(summary, "true|true|true");
    Ok(())
}

fn stale_summary() -> String {
    let note = make_note();
    let open = open_note(&note, "body");
    let first = begin_tab_prompt(&note, open);
    let first_window = current(&note).expect("prompt").2;
    note.answer_prompt_effect(first, CloseDecision::Cancel, first_window, None, false);
    let cleared = current(&note).is_none();

    let second = begin_tab_prompt(&note, open);
    let newer = first != second;
    let second_window = current(&note).expect("prompt").2;
    note.status.set(None);
    note.close_stale.set(false);

    // The Cancel button's stale path still reports stale feedback, but cannot
    // cancel the newer prompt.
    note.answer_prompt_effect(first, CloseDecision::Cancel, second_window, None, true);
    let button_stale = current(&note) == Some((second, open, second_window))
        && note.close_stale.get_untracked()
        && note.status.get_untracked().is_none();

    // Injected old-token Escape is silent and leaves the newer prompt and tab
    // untouched; the current token still cancels normally.
    note.close_stale.set(false);
    note.status.set(None);
    escape::cancel_prompt_for_escape(note, first, second_window);
    let escape_stale = current(&note) == Some((second, open, second_window))
        && !note.close_stale.get_untracked()
        && note.status.get_untracked().is_none()
        && note.session.with(|session| session.view().tabs.len()) == 1;
    escape::cancel_prompt_for_escape(note, second, second_window);
    let escape_current = current(&note).is_none()
        && note.status.get_untracked().as_deref() == Some(CANCELLED)
        && !note.close_stale.get_untracked();
    format!("{cleared}|{newer}|{button_stale}|{escape_stale}|{escape_current}")
}

#[component]
fn StalePromptProbe() -> impl IntoElement {
    let summary = stale_summary();
    nsh_core::element::desktop::window()
        .id("close-prompt-stale-probe")
        .title("Close prompt stale probe")
        .content(move || text(summary.clone()).test_id("close-prompt-stale-probe"))
}

#[test]
fn stale_tokens_cannot_cancel_a_newer_prompt_and_escape_adds_no_stale_feedback()
-> Result<(), String> {
    let summary = run_probe::<StalePromptProbe>("id:close-prompt-stale-probe")?;
    assert_eq!(summary, "true|true|true|true|true");
    Ok(())
}

fn missing_title_snapshot() -> crate::snapshot::LocaleSnapshot {
    use nekooffice_localization::{
        Catalog, CatalogSet, Diagnostic, LanguageTag, MessageId, RawMessage,
    };

    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical() && *id != MessageId::NoteCloseTabTitle)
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
    assert!(resolved.diagnostics().iter().any(|diagnostic| matches!(
        diagnostic,
        Diagnostic::MissingMessage {
            id: MessageId::NoteCloseTabTitle,
            ..
        }
    )));
    crate::snapshot::LocaleSnapshot::from_resolved(
        crate::snapshot::LocaleGeneration::initial(),
        nekooffice_localization::LocalePreference::System,
        resolved,
    )
}

fn missing_title_summary() -> String {
    let snapshot = missing_title_snapshot();
    let title = PromptTitle {
        window: false,
        display: 1,
        title: "draft".to_owned(),
        title_kind: crate::note::TabTitleKind::Literal,
    };
    let title_unavailable = !copy::title_available(&snapshot, &title)
        && copy::title_text(&snapshot, &title) == "[unavailable]";
    let cancel_ready = PromptChoice::Cancel.enabled(false, false)
        && PromptChoice::Cancel.decision() == Some(CloseDecision::Cancel);

    let escape_note = make_note();
    escape_note.locale_snapshot.set(snapshot.clone());
    let open = open_note(&escape_note, "body");
    let _token = begin_tab_prompt(&escape_note, open);
    let escape_ok = escape::handle_escape(escape_note)
        && current(&escape_note).is_none()
        && escape_note.status.get_untracked().as_deref() == Some(CANCELLED)
        && !escape_note.close_stale.get_untracked();

    let button_note = make_note();
    button_note.locale_snapshot.set(snapshot);
    let open = open_note(&button_note, "body");
    let token = begin_tab_prompt(&button_note, open);
    let decision = PromptChoice::Cancel.decision().expect("cancel decision");
    button_note.answer_prompt_effect(token, decision, false, None, true);
    let button_ok = current(&button_note).is_none()
        && button_note.status.get_untracked().as_deref() == Some(CANCELLED);
    format!("{title_unavailable}|{cancel_ready}|{escape_ok}|{button_ok}")
}

#[component]
fn MissingTitleProbe() -> impl IntoElement {
    let summary = missing_title_summary();
    nsh_core::element::desktop::window()
        .id("close-prompt-missing-title-probe")
        .title("Close prompt missing title probe")
        .content(move || text(summary.clone()).test_id("close-prompt-missing-title-probe"))
}

#[test]
fn missing_title_keeps_cancel_button_and_escape_answerable_without_reading_title()
-> Result<(), String> {
    let summary = run_probe::<MissingTitleProbe>("id:close-prompt-missing-title-probe")?;
    assert_eq!(summary, "true|true|true|true");
    Ok(())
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
