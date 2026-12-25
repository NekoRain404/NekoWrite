//! Internal hosts for Note action feedback: missing catalogs plus synthetic
//! pending/StateChanged/RevisionExhausted states that public UI cannot reach.

use super::note_close_prompt::close_prompt_panel;
use super::note_history::history_controls;
use super::note_rename::rename_title_slot;
use super::save_copy::{SaveCopyPhase, save_copy_controls};
use super::{CopyContext, NoteFilePorts, NoteKind, NoteSeed, NoteUi};
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
use nekooffice_docs::CloseProgress;
use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, LanguageTag, LocalePreference, Message, MessageId, RawMessage,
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

fn open_note(note: NoteUi, body: &str) -> (nekooffice_docs::OpenId, u64) {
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
    (open, generation)
}

fn dirty_prompt(note: NoteUi) -> (nekooffice_docs::OpenId, nekooffice_docs::PromptToken) {
    let (open, _) = open_note(note, "dirty");
    let token = match note
        .session
        .with(|session| session.begin_close_tab(open))
        .expect("close")
    {
        CloseProgress::Prompt(prompt) => prompt.token,
        other => panic!("unexpected close progress: {other:?}"),
    };
    note.sync();
    (open, token)
}

fn set_prompt_copy(
    note: NoteUi,
    token: nekooffice_docs::PromptToken,
    open: nekooffice_docs::OpenId,
    phase: SaveCopyPhase,
) {
    note.save_copy_context.with(|slot| {
        *slot = Some(CopyContext::ClosePrompt { token, open });
    });
    note.save_copy_phase.set(phase);
}

fn start_probe(root: Root, width: f32) -> Result<Headless, String> {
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
fn MissingControlsProbe() -> impl IntoElement {
    let closed = make_note();
    closed.locale_snapshot.set(critical_only_snapshot());
    let (open, generation) = open_note(closed, "draft");
    closed.save_copy_phase.set(SaveCopyPhase::DialogPending);
    closed
        .history_error
        .set(Some(MessageId::NoteHistoryRevisionExhausted));
    let rename_closed = make_note();
    rename_closed.locale_snapshot.set(critical_only_snapshot());
    let (rc_open, _) = open_note(rename_closed, "");
    let form = make_note();
    form.locale_snapshot.set(critical_only_snapshot());
    let (form_open, _) = open_note(form, "");
    form.begin_rename();
    form.rename_text.set(String::new());
    form.rename_error.set(Some(MessageId::NoteRenameEmpty));
    nsh_core::element::desktop::window()
        .id("note-actions-missing")
        .title("Note actions missing catalog probe")
        .content(move || {
            view()
                .flex_col()
                .child(rename_title_slot(rename_closed, rc_open))
                .child(save_copy_controls(closed))
                .child(history_controls(closed, open, generation))
                .child(rename_title_slot(form, form_open))
        })
}

#[component]
fn MissingResultProbe() -> impl IntoElement {
    let running = make_note();
    running.locale_snapshot.set(critical_only_snapshot());
    let _ = open_note(running, "");
    running.save_copy_phase.set(SaveCopyPhase::WorkerRunning);
    let result = make_note();
    result.locale_snapshot.set(critical_only_snapshot());
    let _ = open_note(result, "");
    result.save_copy_phase.set(SaveCopyPhase::Result);
    result.save_copy_status.set(Some(MessageId::NoteCopySaved));
    result
        .save_copy_error
        .set(Some(MessageId::NoteCopyStateChanged));
    nsh_core::element::desktop::window()
        .id("note-actions-missing-result")
        .title("Note actions missing result probe")
        .content(move || {
            view()
                .flex_col()
                .child(save_copy_controls(running))
                .child(save_copy_controls(result))
        })
}

#[component]
fn MissingPromptProbe() -> impl IntoElement {
    let pending = make_note();
    pending.locale_snapshot.set(critical_only_snapshot());
    let (open, token) = dirty_prompt(pending);
    set_prompt_copy(pending, token, open, SaveCopyPhase::DialogPending);
    let result = make_note();
    result.locale_snapshot.set(critical_only_snapshot());
    let (open_result, token_result) = dirty_prompt(result);
    set_prompt_copy(result, token_result, open_result, SaveCopyPhase::Result);
    result
        .save_copy_prompt_status
        .set(Some(MessageId::NoteCopySavedPromptSingle));
    result
        .save_copy_prompt_error
        .set(Some(MessageId::NoteCopyStateChanged));
    nsh_core::element::desktop::window()
        .id("note-actions-missing-prompt")
        .title("Note actions missing prompt probe")
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            view()
                .flex_col()
                .child(close_prompt_panel(pending, win.clone()))
                .child(close_prompt_panel(result, win))
        })
}

#[component]
fn MissingEnabledProbe() -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(critical_only_snapshot());
    let _ = open_note(note, "");
    nsh_core::element::desktop::window()
        .id("note-actions-missing-enabled")
        .title("Note actions missing enabled probe")
        .content(move || save_copy_controls(note))
}

#[test]
fn missing_catalog_renders_placeholders_and_keeps_controls_operable() -> Result<(), String> {
    let snapshot = critical_only_snapshot();
    for row in MessageId::ALL {
        if row.key().starts_with("note.save_copy.")
            || row.key().starts_with("note.undo")
            || row.key().starts_with("note.redo")
            || row.key().starts_with("note.history.")
            || row.key().starts_with("note.rename.")
        {
            assert_eq!(
                text_for(&snapshot, Message::new(*row)),
                "[unavailable]",
                "{row:?}"
            );
        }
    }
    assert_eq!(
        text_for(&snapshot, Message::new(MessageId::NoteCloseCancel)),
        "[unavailable]"
    );
    let mut enabled_app = start_probe(Root::of::<MissingEnabledProbe>(), 960.0)?;
    enabled_app.wait_for("id:note-save-copy")?;
    assert_eq!(
        acc_name(&enabled_app, "id:note-save-copy")?,
        "[unavailable]"
    );
    assert!(enabled_app.screen().enabled("id:note-save-copy")?);
    let mut app = start_probe(Root::of::<MissingControlsProbe>(), 960.0)?;
    app.wait_for("id:note-save-copy")?;
    for selector in [
        "id:note-save-copy",
        "id:note-save-copy-pending",
        "id:note-undo",
        "id:note-redo",
        "id:note-history-error",
        "id:note-rename",
        "id:note-rename-input",
        "id:note-rename-confirm",
        "id:note-rename-cancel",
        "id:note-rename-error",
    ] {
        assert_eq!(acc_name(&app, selector)?, "[unavailable]", "{selector}");
    }
    assert!(
        !app.screen().enabled("id:note-save-copy")?,
        "pending copy keeps its existing disabled state"
    );
    app.press("id:note-rename-confirm")?;
    app.wait_for("id:note-rename-error")?;
    assert_eq!(acc_name(&app, "id:note-rename-error")?, "[unavailable]");
    app.press("id:note-rename-cancel")?;
    app.wait_for_gone("id:note-rename-input", std::time::Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn missing_catalog_result_prompt_and_cancel_are_placeholder() -> Result<(), String> {
    let mut app = start_probe(Root::of::<MissingResultProbe>(), 960.0)?;
    app.wait_for("id:note-save-copy-running")?;
    assert_eq!(
        acc_name(&app, "id:note-save-copy-running")?,
        "[unavailable]"
    );
    assert_eq!(acc_name(&app, "id:note-save-copy-status")?, "[unavailable]");
    assert_eq!(acc_name(&app, "id:note-save-copy-error")?, "[unavailable]");
    let mut prompt = start_probe(Root::of::<MissingPromptProbe>(), 960.0)?;
    prompt.wait_for("id:note-close-save-copy-pending")?;
    assert_eq!(
        acc_name(&prompt, "id:note-close-save-copy-pending")?,
        "[unavailable]"
    );
    assert_eq!(
        acc_name(&prompt, "id:note-close-save-copy-status")?,
        "[unavailable]"
    );
    assert_eq!(
        acc_name(&prompt, "id:note-close-save-copy-error")?,
        "[unavailable]"
    );
    Ok(())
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

#[component]
fn LiveSwitchHostProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("en"));
    let pending = make_note().with_locale_snapshot(locale);
    let _ = open_note(pending, "draft");
    pending.save_copy_phase.set(SaveCopyPhase::DialogPending);
    let state = make_note().with_locale_snapshot(locale);
    let _ = open_note(state, "draft");
    state.save_copy_phase.set(SaveCopyPhase::Result);
    state
        .save_copy_error
        .set(Some(MessageId::NoteCopyStateChanged));
    let history = make_note().with_locale_snapshot(locale);
    let (open, generation) = open_note(history, "draft");
    history
        .history_error
        .set(Some(MessageId::NoteHistoryRevisionExhausted));
    let prompt_pending = make_note().with_locale_snapshot(locale);
    let (pp_open, pp_token) = dirty_prompt(prompt_pending);
    set_prompt_copy(
        prompt_pending,
        pp_token,
        pp_open,
        SaveCopyPhase::DialogPending,
    );
    let prompt_state = make_note().with_locale_snapshot(locale);
    let (ps_open, ps_token) = dirty_prompt(prompt_state);
    set_prompt_copy(prompt_state, ps_token, ps_open, SaveCopyPhase::Result);
    prompt_state
        .save_copy_prompt_error
        .set(Some(MessageId::NoteCopyStateChanged));
    nsh_core::element::desktop::window()
        .id("note-actions-live-host")
        .title("Note actions live host probe")
        .content(move || {
            bind_locale_key("f1", locale, builtin_snapshot("zh-CN"));
            bind_locale_key("f2", locale, builtin_snapshot("ja"));
            bind_locale_key("f3", locale, builtin_snapshot("es"));
            bind_locale_key("f4", locale, critical_only_snapshot());
            let win = nsh_core::element::desktop::current_window();
            view()
                .flex_col()
                .child(save_copy_controls(pending))
                .child(save_copy_controls(state))
                .child(history_controls(history, open, generation))
                .child(close_prompt_panel(prompt_pending, win.clone()))
                .child(close_prompt_panel(prompt_state, win))
                .child(
                    text(move || {
                        let view = history.view.get();
                        let revision = view
                            .active_doc
                            .as_ref()
                            .map(|doc| doc.revision.get().to_string())
                            .unwrap_or_default();
                        format!("{}|{}", revision, view.tabs.len())
                    })
                    .test_id("note-actions-probe-state"),
                )
        })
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

#[test]
fn helper_only_states_switch_locale_live_without_touching_state() -> Result<(), String> {
    let mut app = start_probe(Root::of::<LiveSwitchHostProbe>(), 960.0)?;
    app.wait_for("id:note-save-copy-pending")?;
    let checks = [
        ("id:note-save-copy-pending", MessageId::NoteSaveCopyPending),
        ("id:note-save-copy-error", MessageId::NoteCopyStateChanged),
        (
            "id:note-history-error",
            MessageId::NoteHistoryRevisionExhausted,
        ),
        (
            "id:note-close-save-copy-pending",
            MessageId::NoteSaveCopyPending,
        ),
        (
            "id:note-close-save-copy-error",
            MessageId::NoteCopyStateChanged,
        ),
    ];
    for (selector, id) in checks {
        assert_eq!(
            acc_name(&app, selector)?,
            text_for(&builtin_snapshot("en"), Message::new(id)),
            "{selector} en"
        );
    }
    let state_before = acc_name(&app, "id:note-actions-probe-state")?;
    assert!(state_before.starts_with("1|"), "{state_before}");
    for (key, locale) in [("f1", "zh-CN"), ("f2", "ja"), ("f3", "es")] {
        app.press_key(key)?;
        for (selector, id) in checks {
            wait_name(
                &mut app,
                selector,
                &text_for(&builtin_snapshot(locale), Message::new(id)),
            )?;
        }
        assert_eq!(acc_name(&app, "id:note-actions-probe-state")?, state_before);
    }
    app.press_key("f4")?;
    for (selector, _) in checks {
        wait_name(&mut app, selector, "[unavailable]")?;
    }
    assert_eq!(acc_name(&app, "id:note-actions-probe-state")?, state_before);
    Ok(())
}

fn history_probe_for(snapshot: LocaleSnapshot) -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(snapshot);
    let (open, generation) = open_note(note, "draft");
    note.history_error
        .set(Some(MessageId::NoteHistoryRevisionExhausted));
    nsh_core::element::desktop::window()
        .id("note-actions-history-layout")
        .title("Note actions history layout probe")
        .content(move || history_controls(note, open, generation))
}

#[component]
fn EsHistoryLayoutProbe() -> impl IntoElement {
    history_probe_for(builtin_snapshot("es"))
}

#[component]
fn JaHistoryLayoutProbe() -> impl IntoElement {
    history_probe_for(builtin_snapshot("ja"))
}

#[component]
fn ZhHistoryLayoutProbe() -> impl IntoElement {
    history_probe_for(builtin_snapshot("zh-CN"))
}

#[component]
fn MissingHistoryLayoutProbe() -> impl IntoElement {
    history_probe_for(critical_only_snapshot())
}

fn run_history_layout<C: nsh_core::element::Component>(
    label: &str,
    width: f32,
) -> Result<(), String>
where
    C::Props: Default,
{
    let mut app =
        start_probe(Root::of::<C>(), width).map_err(|e| format!("{label} {width}: {e}"))?;
    app.wait_for("id:note-history-error")?;
    layout_inside(&app, "id:note-history-error", width)?;
    layout_inside(&app, "id:note-undo", width)?;
    layout_inside(&app, "id:note-redo", width)?;
    Ok(())
}

#[test]
fn note_history_error_layout_fits_420_and_960_for_long_locales() -> Result<(), String> {
    for width in [420.0, 960.0] {
        run_history_layout::<EsHistoryLayoutProbe>("es", width)?;
        run_history_layout::<JaHistoryLayoutProbe>("ja", width)?;
        run_history_layout::<ZhHistoryLayoutProbe>("zh-CN", width)?;
        run_history_layout::<MissingHistoryLayoutProbe>("missing", width)?;
    }
    Ok(())
}
