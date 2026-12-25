//! Internal hosts for missing catalogs and helper-only save/close states.

use super::note_close_prompt::close_prompt_panel;
use super::note_save_history_view::save_history_warning;
use super::{
    CloseBlocked, NoteFilePorts, NoteKind, NoteSeed, NoteUi, SavePhase, close_feedback,
    save_controls,
};
use crate::route::HOME_ROUTE_ID;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
use nekooffice_docs::{CloseProgress, SaveOutcome, SaveTargetId};
use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    Catalog, CatalogSet, LanguageTag, LocalePreference, Message, MessageId, RawMessage,
};
use nekooffice_platform::SelectedFileTarget;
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

fn make_note_with_locale(locale: Signal<LocaleSnapshot>) -> NoteUi {
    make_note().with_locale_snapshot(locale)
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
    if !body.is_empty() {
        note.session
            .with(|session| session.edit_from_editor(open, generation, None, body))
            .expect("edit");
    }
    note.sync();
    (open, generation)
}

fn bound_no_baseline_note(note: NoteUi) -> NoteUi {
    let (open, _) = open_note(note, "body");
    let captured = note
        .session
        .with(|session| session.capture_active_save())
        .expect("capture");
    let target_id = SaveTargetId::new("first-save:1");
    let super::FirstSaveStart::Started { ticket, .. } = note
        .session
        .with(|session| session.begin_first_save(open, captured.revision, target_id.clone()))
    else {
        panic!("expected started");
    };
    let completion = note
        .session
        .with(|session| session.complete_first_save(ticket, SaveOutcome::Saved));
    assert!(matches!(
        completion.result,
        nekooffice_docs::SaveResult::Clean | nekooffice_docs::SaveResult::StillDirty
    ));
    let target = SelectedFileTarget::new("/tmp/nko-missing-bound.md").expect("target");
    assert!(
        note.session
            .with(|session| { session.record_bound_target(open, target_id, target, None) })
    );
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("remount");
    note.session
        .with(|session| session.edit_from_editor(open, generation, None, "changed"))
        .expect("edit");
    note.sync();
    let _ = generation;
    note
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

#[component]
fn LiveSaveHostProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("en"));
    let pending = make_note_with_locale(locale);
    let _ = open_note(pending, "");
    pending.save_phase.set(SavePhase::DialogPending);
    let running = make_note_with_locale(locale);
    let _ = open_note(running, "");
    running.save_phase.set(SavePhase::WorkerRunning);
    let status = make_note_with_locale(locale);
    let _ = open_note(status, "");
    status.save_phase.set(SavePhase::Result);
    status.save_status.set(Some(MessageId::NoteSaveSaved));
    let error = make_note_with_locale(locale);
    let _ = open_note(error, "");
    error.save_phase.set(SavePhase::Result);
    error.save_error.set(Some(MessageId::NoteSaveUnknown));
    let warning = make_note_with_locale(locale);
    let _ = open_note(warning, "");
    warning.save_phase.set(SavePhase::Result);
    warning
        .save_history_warning
        .set(Some(MessageId::NoteReplaceHistoryPendingWarning));
    let prompt = make_note_with_locale(locale);
    let (_, _) = dirty_prompt(prompt);
    prompt.close_stale.set(true);
    prompt.close_blocked.set(Some(CloseBlocked::NoSaveTarget));
    nsh_core::element::desktop::window()
        .id("note-save-live-host")
        .title("Note save live host probe")
        .content(move || {
            bind_locale_key("f1", locale, builtin_snapshot("zh-CN"));
            bind_locale_key("f2", locale, builtin_snapshot("ja"));
            bind_locale_key("f3", locale, builtin_snapshot("es"));
            bind_locale_key("f4", locale, critical_only_snapshot());
            let win = nsh_core::element::desktop::current_window();
            view()
                .flex_col()
                .child(save_controls(pending))
                .child(save_controls(running))
                .child(save_controls(status))
                .child(save_controls(error))
                .child(save_history_warning(warning))
                .child(close_prompt_panel(prompt, win))
                .child(close_feedback(prompt))
        })
}

#[component]
fn TrashHostProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("en"));
    let trash = make_note_with_locale(locale);
    let (open, _) = open_note(trash, "");
    let revision = trash.view.get_untracked().active_doc.expect("doc").revision;
    trash.trash_reservations.set(vec![super::TrashReservation {
        open,
        revision,
        generation: 1,
        discard: false,
        display_name: "draft.md".to_owned(),
    }]);
    trash.sync();
    nsh_core::element::desktop::window()
        .id("note-save-trash-host")
        .title("Note save trash host")
        .content(move || {
            bind_locale_key("f1", locale, builtin_snapshot("zh-CN"));
            bind_locale_key("f2", locale, builtin_snapshot("ja"));
            bind_locale_key("f3", locale, builtin_snapshot("es"));
            bind_locale_key("f4", locale, critical_only_snapshot());
            save_controls(trash)
        })
}

#[test]
fn helper_states_switch_locale_live_and_missing_catalog_renders_placeholders() -> Result<(), String>
{
    let mut app = start_probe(Root::of::<LiveSaveHostProbe>(), 960.0)?;
    app.wait_for("id:note-save-pending")?;
    let checks = [
        ("id:note-save-pending", MessageId::NoteSavePending),
        ("id:note-save-running", MessageId::NoteSaveRunning),
        ("id:note-save-status", MessageId::NoteSaveSaved),
        ("id:note-save-error", MessageId::NoteSaveUnknown),
        (
            "id:note-save-history-warning",
            MessageId::NoteReplaceHistoryPendingWarning,
        ),
        (
            "id:note-close-save-reason",
            MessageId::NoteCloseSaveReasonTargetless,
        ),
        ("id:note-close-stale", MessageId::NoteCloseStale),
        (
            "id:note-close-blocked",
            MessageId::NoteCloseSaveReasonTargetless,
        ),
    ];
    for (selector, id) in checks {
        assert_eq!(
            acc_name(&app, selector)?,
            crate::selector::text_for(&builtin_snapshot("en"), Message::new(id)),
            "{selector} en"
        );
    }
    for (key, locale) in [("f1", "zh-CN"), ("f2", "ja"), ("f3", "es")] {
        app.press_key(key)?;
        for (selector, id) in checks {
            wait_name(
                &mut app,
                selector,
                &crate::selector::text_for(&builtin_snapshot(locale), Message::new(id)),
            )?;
        }
    }
    app.press_key("f4")?;
    for (selector, _) in checks {
        wait_name(&mut app, selector, "[unavailable]")?;
    }
    let mut trash = start_probe(Root::of::<TrashHostProbe>(), 960.0)?;
    trash.wait_for("id:note-save-reason")?;
    for (key, locale) in [("f1", "zh-CN"), ("f2", "ja"), ("f3", "es")] {
        trash.press_key(key)?;
        wait_name(
            &mut trash,
            "id:note-save-reason",
            &crate::selector::text_for(
                &builtin_snapshot(locale),
                Message::new(MessageId::TrashBusy),
            ),
        )?;
    }
    trash.press_key("f4")?;
    wait_name(&mut trash, "id:note-save-reason", "[unavailable]")?;
    Ok(())
}

#[component]
fn MissingEnabledProbe() -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(critical_only_snapshot());
    let _ = open_note(note, "");
    let prompt = make_note();
    prompt.locale_snapshot.set(critical_only_snapshot());
    let _ = dirty_prompt(prompt);
    nsh_core::element::desktop::window()
        .id("note-save-missing-enabled")
        .title("Note save missing enabled probe")
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            view()
                .flex_col()
                .child(save_controls(note))
                .child(close_prompt_panel(prompt, win))
        })
}

#[test]
fn missing_catalog_keeps_save_and_close_prompt_controls_operable() -> Result<(), String> {
    let mut app = start_probe(Root::of::<MissingEnabledProbe>(), 960.0)?;
    app.wait_for("id:note-save")?;
    assert_eq!(acc_name(&app, "id:note-save")?, "[unavailable]");
    assert!(app.screen().enabled("id:note-save")?);
    assert!(!app.screen().enabled("id:note-close-save")?);
    assert!(app.screen().enabled("id:note-close-cancel")?);
    assert!(app.screen().enabled("id:note-close-save-copy")?);
    assert!(app.screen().enabled("id:note-close-discard")?);
    Ok(())
}

#[component]
fn NoBaselineHostProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("en"));
    let note = bound_no_baseline_note(make_note_with_locale(locale));
    nsh_core::element::desktop::window()
        .id("note-save-no-baseline-host")
        .title("Note save no baseline host")
        .content(move || {
            bind_locale_key("f1", locale, builtin_snapshot("zh-CN"));
            bind_locale_key("f2", locale, builtin_snapshot("ja"));
            bind_locale_key("f3", locale, builtin_snapshot("es"));
            bind_locale_key("f4", locale, critical_only_snapshot());
            save_controls(note)
        })
}

#[component]
fn RestorePendingHostProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("en"));
    let note = make_note_with_locale(locale);
    let _ = open_note(note, "");
    note.history_restore_pending.set(true);
    nsh_core::element::desktop::window()
        .id("note-save-restore-pending-host")
        .title("Note save restore pending host")
        .content(move || {
            bind_locale_key("f1", locale, builtin_snapshot("zh-CN"));
            bind_locale_key("f2", locale, builtin_snapshot("ja"));
            bind_locale_key("f3", locale, builtin_snapshot("es"));
            bind_locale_key("f4", locale, critical_only_snapshot());
            save_controls(note)
        })
}

#[test]
fn no_baseline_and_restore_reason_switch_live_and_missing() -> Result<(), String> {
    let mut no_baseline = start_probe(Root::of::<NoBaselineHostProbe>(), 960.0)?;
    no_baseline.wait_for("id:note-save-reason")?;
    let mut restore = start_probe(Root::of::<RestorePendingHostProbe>(), 960.0)?;
    restore.wait_for("id:note-save-reason")?;
    let cases: [(&str, MessageId); 3] = [
        ("zh-CN", MessageId::NoteSaveNoBaseline),
        ("ja", MessageId::NoteSaveNoBaseline),
        ("es", MessageId::NoteSaveNoBaseline),
    ];
    for (key, (locale, id)) in ["f1", "f2", "f3"].into_iter().zip(cases) {
        no_baseline.press_key(key)?;
        wait_name(
            &mut no_baseline,
            "id:note-save-reason",
            &crate::selector::text_for(&builtin_snapshot(locale), Message::new(id)),
        )?;
    }
    no_baseline.press_key("f4")?;
    wait_name(&mut no_baseline, "id:note-save-reason", "[unavailable]")?;

    let restore_cases: [(&str, MessageId); 3] = [
        ("zh-CN", MessageId::NoteSaveReasonRestorePending),
        ("ja", MessageId::NoteSaveReasonRestorePending),
        ("es", MessageId::NoteSaveReasonRestorePending),
    ];
    for (key, (locale, id)) in ["f1", "f2", "f3"].into_iter().zip(restore_cases) {
        restore.press_key(key)?;
        wait_name(
            &mut restore,
            "id:note-save-reason",
            &crate::selector::text_for(&builtin_snapshot(locale), Message::new(id)),
        )?;
    }
    restore.press_key("f4")?;
    wait_name(&mut restore, "id:note-save-reason", "[unavailable]")?;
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
fn HelperLayoutProbe() -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(builtin_snapshot("es"));
    let _ = open_note(note, "");
    note.save_phase.set(SavePhase::Result);
    note.save_error.set(Some(MessageId::NoteSaveUnknown));
    let warning = make_note();
    warning.locale_snapshot.set(builtin_snapshot("es"));
    let _ = open_note(warning, "");
    warning
        .save_history_warning
        .set(Some(MessageId::NoteReplaceHistoryPendingWarning));
    let prompt = make_note();
    prompt.locale_snapshot.set(builtin_snapshot("es"));
    let _ = dirty_prompt(prompt);
    prompt.close_stale.set(true);
    prompt
        .close_blocked
        .set(Some(CloseBlocked::DocumentChanged));
    nsh_core::element::desktop::window()
        .id("note-save-helper-layout")
        .title("Note save helper layout")
        .content(move || {
            let win = nsh_core::element::desktop::current_window();
            view()
                .flex_col()
                .child(save_controls(note))
                .child(save_history_warning(warning))
                .child(close_prompt_panel(prompt, win))
                .child(close_feedback(prompt))
        })
}

#[test]
fn helper_only_feedback_fits_420_and_960_for_long_copy() -> Result<(), String> {
    for width in [420.0, 960.0] {
        let mut app = start_probe(Root::of::<HelperLayoutProbe>(), width)?;
        app.wait_for("id:note-save-error")?;
        for selector in [
            "id:note-save-error",
            "id:note-save-history-warning",
            "id:note-close-save-reason",
            "id:note-close-stale",
            "id:note-close-blocked",
        ] {
            layout_inside(&app, selector, width)?;
        }
    }
    Ok(())
}

#[component]
fn PendingLayoutProbe() -> impl IntoElement {
    let note = make_note();
    note.locale_snapshot.set(builtin_snapshot("es"));
    let _ = open_note(note, "");
    note.save_phase.set(SavePhase::DialogPending);
    nsh_core::element::desktop::window()
        .id("note-save-pending-layout")
        .title("Note save pending layout")
        .content(move || save_controls(note))
}

// Helper-only: these close blocks need synthesized docs outcomes that
// app_root cannot stably produce.
#[component]
fn NoTargetCloseBlockProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("en"));
    let note = make_note_with_locale(locale);
    let _ = dirty_prompt(note);
    note.close_blocked.set(Some(CloseBlocked::NoSaveTarget));
    nsh_core::element::desktop::window()
        .id("note-close-targetless-host")
        .title("Note close targetless host")
        .content(move || {
            bind_locale_key("f1", locale, builtin_snapshot("zh-CN"));
            bind_locale_key("f2", locale, builtin_snapshot("ja"));
            bind_locale_key("f3", locale, builtin_snapshot("es"));
            bind_locale_key("f4", locale, critical_only_snapshot());
            close_feedback(note)
        })
}

#[component]
fn OtherCloseBlockProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("en"));
    let note = make_note_with_locale(locale);
    let _ = dirty_prompt(note);
    note.close_blocked.set(Some(CloseBlocked::Other));
    nsh_core::element::desktop::window()
        .id("note-close-other-host")
        .title("Note close other host")
        .content(move || {
            bind_locale_key("f1", locale, builtin_snapshot("zh-CN"));
            bind_locale_key("f2", locale, builtin_snapshot("ja"));
            bind_locale_key("f3", locale, builtin_snapshot("es"));
            bind_locale_key("f4", locale, critical_only_snapshot());
            close_feedback(note)
        })
}

#[component]
fn RestoreCloseBlockProbe() -> impl IntoElement {
    let locale = signal(builtin_snapshot("en"));
    let note = make_note_with_locale(locale);
    let _ = dirty_prompt(note);
    note.close_blocked.set(Some(CloseBlocked::RestoreInFlight));
    nsh_core::element::desktop::window()
        .id("note-close-restore-host")
        .title("Note close restore host")
        .content(move || {
            bind_locale_key("f1", locale, builtin_snapshot("zh-CN"));
            bind_locale_key("f2", locale, builtin_snapshot("ja"));
            bind_locale_key("f3", locale, builtin_snapshot("es"));
            bind_locale_key("f4", locale, critical_only_snapshot());
            close_feedback(note)
        })
}

fn assert_close_block_live(app: &mut Headless, id: MessageId) -> Result<(), String> {
    app.wait_for("id:note-close-blocked")?;
    assert_eq!(
        acc_name(app, "id:note-close-blocked")?,
        crate::selector::text_for(&builtin_snapshot("en"), Message::new(id))
    );
    for (key, locale) in [("f1", "zh-CN"), ("f2", "ja"), ("f3", "es")] {
        app.press_key(key)?;
        wait_name(
            app,
            "id:note-close-blocked",
            &crate::selector::text_for(&builtin_snapshot(locale), Message::new(id)),
        )?;
    }
    app.press_key("f4")?;
    wait_name(app, "id:note-close-blocked", "[unavailable]")?;
    Ok(())
}

#[test]
fn other_and_restore_close_blocks_switch_live_and_missing() -> Result<(), String> {
    assert_close_block_live(
        &mut start_probe(Root::of::<OtherCloseBlockProbe>(), 960.0)?,
        MessageId::NoteCloseBlockedOther,
    )?;
    assert_close_block_live(
        &mut start_probe(Root::of::<RestoreCloseBlockProbe>(), 960.0)?,
        MessageId::NoteCloseBlockedRestore,
    )?;
    Ok(())
}

#[test]
fn helper_missing_states_fit_420_and_960() -> Result<(), String> {
    for width in [420.0, 960.0] {
        let mut pending = start_probe(Root::of::<PendingLayoutProbe>(), width)?;
        pending.wait_for("id:note-save-pending")?;
        for selector in ["id:note-save-reason", "id:note-save-pending"] {
            layout_inside(&pending, selector, width)?;
        }
        let mut no_baseline = start_probe(Root::of::<NoBaselineHostProbe>(), width)?;
        no_baseline.wait_for("id:note-save-reason")?;
        no_baseline.press_key("f3")?;
        wait_name(
            &mut no_baseline,
            "id:note-save-reason",
            &crate::selector::text_for(
                &builtin_snapshot("es"),
                Message::new(MessageId::NoteSaveNoBaseline),
            ),
        )?;
        layout_inside(&no_baseline, "id:note-save-reason", width)?;
        let mut no_target = start_probe(Root::of::<NoTargetCloseBlockProbe>(), width)?;
        no_target.wait_for("id:note-close-blocked")?;
        no_target.press_key("f3")?;
        wait_name(
            &mut no_target,
            "id:note-close-blocked",
            &crate::selector::text_for(
                &builtin_snapshot("es"),
                Message::new(MessageId::NoteCloseSaveReasonTargetless),
            ),
        )?;
        layout_inside(&no_target, "id:note-close-blocked", width)?;
        let mut other = start_probe(Root::of::<OtherCloseBlockProbe>(), width)?;
        other.wait_for("id:note-close-blocked")?;
        other.press_key("f3")?;
        wait_name(
            &mut other,
            "id:note-close-blocked",
            &crate::selector::text_for(
                &builtin_snapshot("es"),
                Message::new(MessageId::NoteCloseBlockedOther),
            ),
        )?;
        layout_inside(&other, "id:note-close-blocked", width)?;
    }
    Ok(())
}

#[component]
fn MissingDisabledProbe() -> impl IntoElement {
    let note = bound_no_baseline_note(make_note());
    note.locale_snapshot.set(critical_only_snapshot());
    nsh_core::element::desktop::window()
        .id("note-save-missing-disabled")
        .title("Note save missing disabled probe")
        .content(move || save_controls(note))
}

#[test]
fn missing_catalog_keeps_disabled_save_disabled_and_unavailable() -> Result<(), String> {
    let mut app = start_probe(Root::of::<MissingDisabledProbe>(), 960.0)?;
    app.wait_for("id:note-save")?;
    assert_eq!(acc_name(&app, "id:note-save")?, "[unavailable]");
    assert!(!app.screen().enabled("id:note-save")?);
    assert_eq!(acc_name(&app, "id:note-save-reason")?, "[unavailable]");
    Ok(())
}
