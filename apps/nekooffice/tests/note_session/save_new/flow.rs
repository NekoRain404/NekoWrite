use super::*;

#[test]
fn save_new_empty_clean_revision_zero_uses_frozen_dialog_shape_and_writes_empty_file()
-> Result<(), String> {
    let (mut app, fake) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut app, false)?;
    assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
    assert!(!present(&app, "id:note-save-reason")?);
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-save"))?
            .expect("save node")
            .name,
        SAVE_AVAILABLE
    );
    assert_eq!(view_text(&app, "id:note-dirty-status"), TARGETLESS_CLEAN);
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Memory source (not saved)"
    );

    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;

    let requests = dialog_requests(&app);
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].title.as_deref(), Some("Save"));
    assert_eq!(requests[0].button_label.as_deref(), Some("Save"));
    assert_eq!(requests[0].file_name.as_deref(), Some("Untitled.md"));
    assert_eq!(requests[0].filters.len(), 1);
    assert_eq!(requests[0].filters[0].name, "Markdown");
    assert_eq!(requests[0].filters[0].extensions, vec!["md", "mdx"]);

    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].target, std::ffi::OsString::from(VALID_PATH));
    assert_eq!(calls[0].bytes, b"");
    assert_eq!(calls[0].attempt, 1);
    assert!(!calls[0].cancel.is_cancelled());

    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_CLEAN);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Document source"
    );
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert!(!app.screen().enabled("id:note-save")?);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_BOUND_CLEAN);
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-save"))?
            .expect("disabled save node")
            .name,
        SAVE_DISABLED
    );
    assert!(app.press("id:note-save").is_err());
    assert_eq!(view_text(&app, "id:note-save-status"), SAVED_STATUS);
    Ok(())
}

#[test]
fn edited_document_save_writes_assembled_bytes_and_marks_bound_clean() -> Result<(), String> {
    let (mut app, fake) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "body\n")?;
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    assert_eq!(fake.calls()[0].bytes, b"body\n");
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_CLEAN);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_BOUND_CLEAN);
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Document source"
    );
    Ok(())
}

#[test]
fn opened_copy_save_preserves_exact_source_and_hides_open_copy_notice() -> Result<(), String> {
    let (mut app, fake) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    let raw = "\u{feff}---\r\ntitle: x\r\n---\r\n\r\nbody\r\n";
    open_copy(&mut app, "source.mdx", raw)?;
    assert_eq!(
        view_text(&app, "id:note-open-copy-notice"),
        OPEN_COPY_NOTICE
    );
    assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
    assert!(!present(&app, "id:note-save-reason")?);
    save_path(&mut app, VALID_MDX_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    assert_eq!(fake.calls()[0].bytes, raw.as_bytes());
    let requests = dialog_requests(&app);
    assert_eq!(requests[0].file_name.as_deref(), Some("Untitled.mdx"));
    assert!(!present(&app, "id:note-open-copy-notice")?);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_CLEAN);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Document source"
    );
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_BOUND_CLEAN);
    Ok(())
}

#[test]
fn save_dialog_cancel_unavailable_and_pending_text_are_exact() -> Result<(), String> {
    let (mut cancel, cancel_fake) = start_save_new_app(Vec::new())?;
    new_note(&mut cancel, false)?;
    cancel.on_pick_save_path(None)?;
    cancel.press("id:note-save")?;
    wait_save_status(&mut cancel, DIALOG_CANCELLED)?;
    assert_eq!(cancel_fake.call_count(), 0);
    assert_eq!(view_text(&cancel, "id:note-save"), SAVE_AVAILABLE);
    assert!(!present(&cancel, "id:note-save-reason")?);
    assert_eq!(view_text(&cancel, "id:note-dirty-status"), TARGETLESS_CLEAN);
    assert_eq!(view_text(&cancel, "id:note-tab-1"), "#1 Untitled MD");

    let (mut failed, failed_fake) = start_save_new_app(Vec::new())?;
    new_note(&mut failed, false)?;
    failed.press("id:note-save")?;
    wait_save_error(&mut failed, DIALOG_FAILED)?;
    assert_eq!(failed_fake.call_count(), 0);
    assert!(failed.screen().file_requests().is_empty());
    assert_eq!(view_text(&failed, "id:note-save"), SAVE_AVAILABLE);
    assert!(!present(&failed, "id:note-save-reason")?);
    assert_eq!(view_text(&failed, "id:note-revision"), "Revision 0");

    let (mut pending, _fake) = start_save_new_app(Vec::new())?;
    new_note(&mut pending, false)?;
    pending.on_pick_save_path(None)?;
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    pending.observe(move |_step, batch| {
        for item in &batch.items {
            if let nsh_core::MountItem::Text { text, .. } = item {
                sink.lock().expect("observe").push(text.text.to_string());
            }
        }
    });
    pending.press("id:note-save")?;
    wait_save_status(&mut pending, DIALOG_CANCELLED)?;
    let seen = seen.lock().expect("observe");
    assert!(
        seen.iter().any(|text| text.contains(SAVE_PENDING)),
        "pending selector text should render before the answer: {seen:?}"
    );
    Ok(())
}

#[test]
fn save_path_format_size_errors_are_exact_and_leave_targetless_retry_available()
-> Result<(), String> {
    let (mut app, fake) = start_save_new_app(Vec::new())?;
    new_note(&mut app, false)?;
    for (path, expected) in [
        ("relative.md", PATH_INVALID),
        ("/", PATH_INVALID),
        ("/tmp/dir/", PATH_INVALID),
        ("/tmp/./a.md", PATH_INVALID),
        ("/tmp/../a.md", PATH_INVALID),
        ("/tmp/a.txt", EXTENSION),
        ("/tmp/file.md.txt", EXTENSION),
        ("/tmp/no-extension", EXTENSION),
        ("/tmp/a.mdx", FORMAT_MISMATCH),
        (
            Box::leak(format!("/tmp/{}.md", "a".repeat(300)).into_boxed_str()),
            PATH_INVALID,
        ),
    ] {
        save_path(&mut app, path)?;
        app.press("id:note-save")?;
        wait_save_error(&mut app, expected)?;
        assert_eq!(fake.call_count(), 0, "path {path:?}");
        assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
        assert!(!present(&app, "id:note-save-reason")?);
        assert_eq!(view_text(&app, "id:note-dirty-status"), TARGETLESS_CLEAN);
        assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    }

    let (mut mdx, mdx_fake) = start_save_new_app(Vec::new())?;
    new_note(&mut mdx, true)?;
    save_path(&mut mdx, VALID_PATH)?;
    mdx.press("id:note-save")?;
    wait_save_error(&mut mdx, FORMAT_MISMATCH)?;
    assert_eq!(mdx_fake.call_count(), 0);
    assert_eq!(view_text(&mdx, "id:note-tab-1"), "#1 Untitled MDX");

    let (mut huge, huge_fake) = start_save_new_app(Vec::new())?;
    new_note(&mut huge, false)?;
    paste_editor(&mut huge, &"a".repeat(8_388_609))?;
    save_path(&mut huge, VALID_PATH)?;
    huge.press("id:note-save")?;
    wait_save_error(&mut huge, TOO_LARGE)?;
    assert_eq!(huge_fake.call_count(), 0);
    assert_eq!(view_text(&huge, "id:note-revision"), "Revision 1");
    assert_eq!(view_text(&huge, "id:note-dirty-status"), TARGETLESS_DIRTY);
    Ok(())
}

#[test]
fn failed_first_save_can_retry_with_a_new_path_and_ticket() -> Result<(), String> {
    let (mut app, fake) = start_save_new_app(vec![
        PortStep::Immediate(SelectedFileWriteOutcome::TargetExists),
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "content")?;
    let stale_path = "/tmp/nko-save-new/exists.md";
    save_path(&mut app, stale_path)?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, TARGET_EXISTS)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
    assert_eq!(view_text(&app, "id:note-dirty-status"), TARGETLESS_DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    // Target-bound disabled reason is not shown while the tab remains targetless.
    assert!(!present(&app, "id:note-save-reason")?);

    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    let calls = fake.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].target, std::ffi::OsString::from(stale_path));
    assert_eq!(calls[1].target, std::ffi::OsString::from(VALID_PATH));
    assert!(calls[0].attempt < calls[1].attempt);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_CLEAN);
    Ok(())
}

#[test]
fn every_save_worker_outcome_maps_to_exact_error_without_binding_target() -> Result<(), String> {
    for (outcome, expected) in [
        (SelectedFileWriteOutcome::Cancelled, CANCELLED_PREPUBLISH),
        (SelectedFileWriteOutcome::TargetExists, TARGET_EXISTS),
        (SelectedFileWriteOutcome::TargetConflict, TARGET_CONFLICT),
        (SelectedFileWriteOutcome::Failed, NOT_PUBLISHED),
        (SelectedFileWriteOutcome::ParentMissing, PARENT_MISSING),
        (
            SelectedFileWriteOutcome::ParentNotDirectory,
            PARENT_NOT_DIRECTORY,
        ),
        (SelectedFileWriteOutcome::UnsafePath, SYMLINK),
        (SelectedFileWriteOutcome::PermissionDenied, PERMISSION),
        (SelectedFileWriteOutcome::Unsupported, UNSUPPORTED),
        (SelectedFileWriteOutcome::Unavailable, OS_ERROR),
    ] {
        let (mut app, fake) = start_save_new_app(vec![PortStep::Immediate(outcome)])?;
        new_note(&mut app, false)?;
        paste_editor(&mut app, "content")?;
        save_path(&mut app, VALID_PATH)?;
        app.press("id:note-save")?;
        wait_save_error(&mut app, expected)?;
        assert_eq!(fake.call_count(), 1, "outcome {outcome:?}");
        assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
        assert!(!present(&app, "id:note-save-reason")?);
        assert_eq!(view_text(&app, "id:note-dirty-status"), TARGETLESS_DIRTY);
        assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
        assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");
        assert_eq!(
            view_text(&app, "id:note-memory-source-title"),
            "Memory source (not saved)"
        );
    }
    Ok(())
}

#[test]
fn unconfirmed_clean_revision_zero_unknown_locks_and_blocks_close_without_success()
-> Result<(), String> {
    let (mut app, fake) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::Unconfirmed,
    )])?;
    new_note(&mut app, false)?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, UNKNOWN)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 0");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD ?");
    assert_eq!(view_text(&app, "id:note-dirty-status"), RECONCILING);
    assert!(!present(&app, "id:note-save-status")?);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_RECONCILING);
    assert_eq!(
        view_text(&app, "id:note-memory-source-title"),
        "Document source"
    );
    assert!(app.press("id:note-save").is_err());

    app.press("id:note-tab-close-1")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(!present(&app, "id:note-close-prompt")?);
    assert!(present(&app, "id:note-tab-1")?);

    app.press_window_close("main")?;
    wait_text(&mut app, "id:note-close-blocked", CLOSE_RECONCILING)?;
    assert!(app.window_ids()?.contains(&"main".to_owned()));
    assert!(!present(&app, "id:note-close-prompt")?);
    Ok(())
}

#[test]
fn unconfirmed_dirty_and_worker_panic_bind_lock_with_exact_copy_and_release_lease()
-> Result<(), String> {
    let (mut app, _fake) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::Unconfirmed,
    )])?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "dirty")?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, UNKNOWN)?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD • ?");
    assert_eq!(view_text(&app, "id:note-dirty-status"), RECONCILING);
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_RECONCILING);

    let (mut panic, fake) = start_save_new_app(vec![
        PortStep::Panic,
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    new_note(&mut panic, false)?;
    save_path(&mut panic, VALID_PATH)?;
    panic.press("id:note-save")?;
    wait_save_error(&mut panic, WORKER_PANIC)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(view_text(&panic, "id:note-tab-1"), "#1 Untitled MD ?");
    assert_eq!(view_text(&panic, "id:note-dirty-status"), RECONCILING);
    assert_eq!(view_text(&panic, "id:note-save-reason"), REASON_RECONCILING);
    panic.press_window_close("main")?;
    wait_text(&mut panic, "id:note-close-blocked", CLOSE_RECONCILING)?;
    // The shared worker lease was released by the panic unwinding.
    save_path(&mut panic, "/tmp/nko-save-new/copy.md")?;
    panic.press("id:note-save-copy")?;
    wait_text(&mut panic, "id:note-save-copy-status", SUCCESS_TEXT)?;
    assert_eq!(fake.call_count(), 2);
    Ok(())
}

#[test]
fn unavailable_default_port_and_ticket_exhaustion_fail_closed() -> Result<(), String> {
    let mut app = start_with_default_port()?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "content")?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_error(&mut app, OS_ERROR)?;
    assert_eq!(app.screen().file_requests().len(), 1);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_AVAILABLE);
    assert_eq!(view_text(&app, "id:note-dirty-status"), TARGETLESS_DIRTY);
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");

    let fake = FakePort::new(Vec::new());
    let port: Arc<dyn SelectedFilePort> = Arc::new(fake.clone());
    let mut exhausted = start_save_app(port, Some(u64::MAX), None)?;
    new_note(&mut exhausted, false)?;
    save_path(&mut exhausted, VALID_PATH)?;
    exhausted.press("id:note-save")?;
    wait_save_error(&mut exhausted, TICKET_EXHAUSTED)?;
    assert_eq!(fake.call_count(), 0);
    assert!(exhausted.screen().file_requests().is_empty());
    assert_eq!(view_text(&exhausted, "id:note-save"), SAVE_AVAILABLE);
    assert_eq!(
        view_text(&exhausted, "id:note-dirty-status"),
        TARGETLESS_CLEAN
    );

    let fake = FakePort::new(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)]);
    let port: Arc<dyn SelectedFilePort> = Arc::new(fake.clone());
    let mut edge = start_save_app(port, Some(u64::MAX - 1), None)?;
    new_note(&mut edge, false)?;
    save_path(&mut edge, VALID_PATH)?;
    edge.press("id:note-save")?;
    wait_save_status(&mut edge, SAVED_STATUS)?;
    assert_eq!(fake.call_count(), 1);
    edge.press("id:command-home")?;
    edge.wait_for("id:page-home")?;
    new_note(&mut edge, false)?;
    save_path(&mut edge, VALID_PATH)?;
    edge.press("id:note-save")?;
    wait_save_error(&mut edge, TICKET_EXHAUSTED)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(edge.screen().file_requests().len(), 1);
    Ok(())
}

#[test]
fn save_controls_stay_visible_at_960x640_in_available_and_result_states() -> Result<(), String> {
    let gate = Gate::new();
    let (mut running, fake) = start_save_new_app(vec![PortStep::Blocked {
        gate: gate.clone(),
        outcome: SelectedFileWriteOutcome::Created,
    }])?;
    let _release = ReleaseOnDrop(gate.clone());
    new_note(&mut running, false)?;
    assert_visible_layout(&running, "id:note-save")?;
    save_path(&mut running, VALID_PATH)?;
    running.press("id:note-save")?;
    running.wait_for("id:note-save-running")?;
    assert!(fake.wait_calls(1, Duration::from_secs(5)));
    assert_eq!(view_text(&running, "id:note-save-running"), SAVE_RUNNING);
    assert_eq!(
        view_text(&running, "id:note-save-reason"),
        REASON_SAVE_PENDING
    );
    assert_visible_layout(&running, "id:note-save")?;
    assert_visible_layout(&running, "id:note-save-reason")?;
    assert_visible_layout(&running, "id:note-save-running")?;
    gate.release();
    wait_save_status(&mut running, SAVED_STATUS)?;
    assert_visible_layout(&running, "id:note-save-status")?;
    assert_visible_layout(&running, "id:note-editor")?;
    assert_visible_layout(&running, "id:note-memory-source")?;
    assert_eq!(
        view_text(&running, "id:note-save-reason"),
        REASON_BOUND_CLEAN
    );

    let (mut failed, _fake) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::TargetExists,
    )])?;
    new_note(&mut failed, false)?;
    save_path(&mut failed, VALID_PATH)?;
    failed.press("id:note-save")?;
    wait_save_error(&mut failed, TARGET_EXISTS)?;
    assert_visible_layout(&failed, "id:note-save-error")?;
    assert_visible_layout(&failed, "id:note-save")?;
    Ok(())
}

#[test]
fn ctrl_s_enters_the_same_save_flow_when_enabled_and_writes_the_bound_reason_when_disabled()
-> Result<(), String> {
    let (mut app, fake) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut app, false)?;
    save_path(&mut app, VALID_PATH)?;
    app.press_key("mod+s")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    assert_eq!(fake.call_count(), 1);
    let requests = dialog_requests(&app);
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].title.as_deref(), Some("Save"));
    assert_eq!(requests[0].file_name.as_deref(), Some("Untitled.md"));
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_BOUND_CLEAN);
    app.press_key("mod+s")?;
    assert_eq!(view_text(&app, "id:bootstrap-status"), REASON_BOUND_CLEAN);
    assert_eq!(fake.call_count(), 1);
    assert_eq!(dialog_requests(&app).len(), 1);

    paste_editor(&mut app, "newer")?;
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&app, "id:note-save"), "Save");
    assert!(!present(&app, "id:note-save-reason")?);
    app.press_key("mod+s")?;
    wait_save_error(&mut app, BOUND_SAVE_OS_ERROR)?;
    assert_eq!(fake.call_count(), 1);
    assert_eq!(dialog_requests(&app).len(), 1);
    Ok(())
}

#[test]
fn save_a_copy_still_works_on_a_bound_tab_without_changing_save_state() -> Result<(), String> {
    let (mut app, fake) = start_save_new_app(vec![
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
        PortStep::Immediate(SelectedFileWriteOutcome::Created),
    ])?;
    new_note(&mut app, false)?;
    paste_editor(&mut app, "bound-body")?;
    save_path(&mut app, VALID_PATH)?;
    app.press("id:note-save")?;
    wait_save_status(&mut app, SAVED_STATUS)?;
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_BOUND_CLEAN);
    save_path(&mut app, "/tmp/nko-save-new/copy.md")?;
    app.press("id:note-save-copy")?;
    wait_text(&mut app, "id:note-save-copy-status", SUCCESS_TEXT)?;
    assert_eq!(fake.call_count(), 2);
    assert_eq!(fake.calls()[1].bytes, b"bound-body");
    assert_eq!(view_text(&app, "id:note-save-reason"), REASON_BOUND_CLEAN);
    assert_eq!(view_text(&app, "id:note-save"), SAVE_DISABLED);
    assert_eq!(view_text(&app, "id:note-dirty-status"), BOUND_CLEAN);
    assert!(!present(&app, "id:note-open-copy-notice")?);
    Ok(())
}

#[test]
fn long_unknown_panic_and_bound_dirty_controls_fit_960x640_without_clipping() -> Result<(), String>
{
    let (mut unknown, _) = start_save_new_app(vec![PortStep::Immediate(
        SelectedFileWriteOutcome::Unconfirmed,
    )])?;
    new_note(&mut unknown, false)?;
    save_path(&mut unknown, VALID_PATH)?;
    unknown.press("id:note-save")?;
    wait_save_error(&mut unknown, UNKNOWN)?;
    for selector in [
        "id:note-save",
        "id:note-save-reason",
        "id:note-save-error",
        "id:note-dirty-status",
    ] {
        assert_visible_layout(&unknown, selector)?;
    }

    let (mut panic, _) = start_save_new_app(vec![PortStep::Panic])?;
    new_note(&mut panic, false)?;
    save_path(&mut panic, VALID_PATH)?;
    panic.press("id:note-save")?;
    wait_save_error(&mut panic, WORKER_PANIC)?;
    for selector in [
        "id:note-save",
        "id:note-save-reason",
        "id:note-save-error",
        "id:note-dirty-status",
    ] {
        assert_visible_layout(&panic, selector)?;
    }

    let (mut dirty, _) =
        start_save_new_app(vec![PortStep::Immediate(SelectedFileWriteOutcome::Created)])?;
    new_note(&mut dirty, false)?;
    paste_editor(&mut dirty, "base")?;
    save_path(&mut dirty, VALID_PATH)?;
    dirty.press("id:note-save")?;
    wait_save_status(&mut dirty, SAVED_STATUS)?;
    dirty.type_text("id:note-editor", "!")?;
    assert_eq!(view_text(&dirty, "id:note-dirty-status"), BOUND_DIRTY);
    assert_eq!(view_text(&dirty, "id:note-save"), "Save");
    assert!(!present(&dirty, "id:note-save-reason")?);
    for selector in [
        "id:note-save",
        "id:note-dirty-status",
        "id:note-memory-source-title",
    ] {
        assert_visible_layout(&dirty, selector)?;
    }
    Ok(())
}
