use super::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

const DIRTY: &str = "Unsaved changes — memory only, not saved";

fn write_settings(path: &std::path::Path, bytes: &[u8], mode: u32) {
    std::fs::write(path, bytes).expect("write settings");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("mode");
}

fn json_value(path: &std::path::Path) -> serde_json::Value {
    let bytes = std::fs::read(path).expect("read settings");
    serde_json::from_slice(&bytes).expect("json")
}

#[test]
fn existing_settings_loads_preserves_unknown_fields_saves_and_restores_after_restart()
-> Result<(), String> {
    let base = fresh_base("real-load-save");
    prepare_existing_root(&base);
    let original = br#"{"schema":1,"colorScheme":"dark","extra":{"a":[1,2],"b":true}}"#;
    write_settings(&settings_path(&base), original, 0o600);
    let seed = next_generation_seed();
    let mut app = start_root_app(&base, seed)?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    assert_eq!(background_color(&app), Some(0x171714ff));
    let dark = app
        .screen()
        .accessibility(Some("id:settings-color-dark"))?
        .expect("dark");
    assert_eq!(dark.checked, Some(nsh_core::Checked::True));

    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    let saved = json_value(&settings_path(&base));
    assert_eq!(saved["schema"], 1);
    assert_eq!(saved["colorScheme"], "light");
    assert_eq!(saved["extra"], serde_json::json!({"a":[1,2],"b":true}));
    let meta = std::fs::metadata(settings_path(&base)).expect("metadata");
    assert_eq!(meta.mode() & 0o7777, 0o600);
    assert_eq!(meta.nlink(), 1);
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    drop(app);

    let mut restarted = start_root_app(&base, next_generation_seed())?;
    authorize_existing_root(&mut restarted)?;
    open_settings(&mut restarted)?;
    wait_status(&mut restarted, "loaded", LOADED_TEXT)?;
    let light = restarted
        .screen()
        .accessibility(Some("id:settings-color-light"))?
        .expect("light");
    assert_eq!(light.checked, Some(nsh_core::Checked::True));
    assert_eq!(background_color(&restarted), Some(0xfbfaf6ff));
    assert_eq!(json_value(&settings_path(&base))["extra"]["b"], true);
    Ok(())
}

#[test]
fn corrupt_unsupported_unreadable_settings_are_system_read_only_and_unchanged() -> Result<(), String>
{
    let cases: [(&str, Vec<u8>, u32, &str, &str); 4] = [
        (
            "corrupt",
            br#"{"schema":1,"colorScheme":"dark""#.to_vec(),
            0o600,
            "corrupt",
            CORRUPT_TEXT,
        ),
        (
            "unsupported",
            br#"{"schema":2,"colorScheme":"dark"}"#.to_vec(),
            0o600,
            "unsupported",
            UNSUPPORTED_TEXT,
        ),
        (
            "unsafe-target",
            br#"{"schema":1,"colorScheme":"dark"}"#.to_vec(),
            0o644,
            "unreadable",
            UNREADABLE_TEXT,
        ),
        (
            "too-large",
            {
                let mut bytes = br#"{"schema":1,"x":""#.to_vec();
                bytes.extend(std::iter::repeat_n(b'a', 65_537));
                bytes.extend_from_slice(br#"\"}"#);
                bytes
            },
            0o600,
            "unreadable",
            UNREADABLE_TEXT,
        ),
    ];
    for (tag, bytes, mode, kind, copy) in cases {
        let base = fresh_base(tag);
        prepare_existing_root(&base);
        let path = settings_path(&base);
        write_settings(&path, &bytes, mode);
        let mut app = start_root_app(&base, next_generation_seed())?;
        authorize_existing_root(&mut app)?;
        open_settings(&mut app)?;
        wait_status(&mut app, kind, copy)?;
        let system = app
            .screen()
            .accessibility(Some("id:settings-color-system"))?
            .expect("system");
        assert_eq!(system.checked, Some(nsh_core::Checked::True));
        for selector in [
            "id:settings-color-system",
            "id:settings-color-light",
            "id:settings-color-dark",
        ] {
            assert!(!app.screen().enabled(selector)?);
        }
        assert_eq!(std::fs::read(&path).expect("unchanged bytes"), bytes);
        assert_eq!(
            std::fs::metadata(&path).expect("metadata").mode() & 0o7777,
            mode
        );
        assert!(!app.screen().matches("id:settings-retry")?);
    }
    Ok(())
}

#[test]
fn root_unsafe_invalidates_root_ui_and_recovers_after_fix_and_verify() -> Result<(), String> {
    let base = fresh_base("root-unsafe-recover");
    prepare_existing_root(&base);
    let target = root_file(&base);
    let mut app = start_root_app(&base, next_generation_seed())?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "default", DEFAULT_TEXT)?;
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o500)).expect("0500");
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "root-unsafe", ROOT_UNSAFE_TEXT)?;
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    for selector in [
        "id:settings-color-system",
        "id:settings-color-light",
        "id:settings-color-dark",
    ] {
        assert!(!app.screen().enabled(selector)?);
    }
    app.press("id:settings-close")?;
    app.wait_for("id:page-home")?;
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o700)).expect("0700");
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.wait_for("id:verify-verified-root")?;
    app.press("id:verify-verified-root")?;
    app.wait_for("id:verified-root-confirm-panel")?;
    app.press("id:verified-root-confirm")?;
    app.wait_for("id:verified-root-result-panel")?;
    wait_text(&mut app, "id:verified-root-result-kind", "authorized")?;
    app.press("id:verified-root-close")?;
    app.wait_for("id:page-home")?;
    open_settings(&mut app)?;
    wait_status(&mut app, "default", DEFAULT_TEXT)?;
    assert!(app.screen().enabled("id:settings-color-light")?);
    Ok(())
}

#[test]
fn real_changed_writes_refresh_baseline_and_preserve_latest_choice() -> Result<(), String> {
    let base = fresh_base("real-changed");
    prepare_existing_root(&base);
    write_settings(
        &settings_path(&base),
        br#"{"schema":1,"colorScheme":"system"}"#,
        0o600,
    );
    let mut app = start_root_app(&base, next_generation_seed())?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    // External change after load makes the confirmed baseline stale.
    write_settings(
        &settings_path(&base),
        br#"{"schema":1,"colorScheme":"system","keep":9}"#,
        0o600,
    );
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    let value = json_value(&settings_path(&base));
    assert_eq!(value["colorScheme"], "light");
    assert_eq!(value["keep"], 9);
    Ok(())
}

#[test]
fn unsafe_target_fails_with_fine_copy_and_can_retry_after_fixing() -> Result<(), String> {
    let base = fresh_base("real-unsafe-target");
    prepare_existing_root(&base);
    write_settings(
        &settings_path(&base),
        br#"{"schema":1,"colorScheme":"system"}"#,
        0o600,
    );
    let mut app = start_root_app(&base, next_generation_seed())?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    let path = settings_path(&base);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("0644");
    let before = std::fs::read(&path).expect("before");
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    assert_eq!(std::fs::read(&path).expect("after"), before);
    assert!(app.screen().matches("id:settings-retry")?);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("0600");
    app.press("id:settings-retry")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(json_value(&path)["colorScheme"], "light");
    Ok(())
}

#[test]
fn settings_panel_shares_slot_closes_without_cancel_and_navigation_preserves_state()
-> Result<(), String> {
    let base = fresh_base("panel-lifecycle");
    prepare_existing_root(&base);
    let mut app = start_root_app(&base, next_generation_seed())?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "default", DEFAULT_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    app.press("id:settings-close")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:settings-panel")?);
    open_settings(&mut app)?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-color-light"))?
            .expect("light")
            .checked,
        Some(nsh_core::Checked::True)
    );
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    assert!(!present(&app, "id:settings-panel")?);
    assert!(!present(&app, "id:page-home")?);
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    assert!(present(&app, "id:settings-open")?);
    assert_eq!(view_text(&app, "id:settings-open"), "Settings…");
    open_settings(&mut app)?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    app.press("id:settings-close")?;
    app.wait_for("id:page-home")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!present(&app, "id:settings-open")?);
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    assert!(present(&app, "id:settings-open")?);
    Ok(())
}

#[test]
fn settings_open_gated_by_prompt_and_open_pending_but_not_root_absence() -> Result<(), String> {
    let base = fresh_base("gating");
    prepare_existing_root(&base);
    let mut app = start_root_app(&base, next_generation_seed())?;
    authorize_existing_root(&mut app)?;
    app.wait_for("id:page-home")?;
    new_note(&mut app, false)?;
    paste(&mut app, "draft")?;
    go_home(&mut app)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    assert!(present(&app, "id:settings-open")?);
    assert!(!app.screen().enabled("id:settings-open")?);
    app.press("id:note-close-cancel")?;
    app.wait_for_gone("id:note-close-prompt", std::time::Duration::from_secs(2))?;
    app.answer_picks_myself();
    app.press("id:note-home-open-file")?;
    app.wait_for("id:note-open-pending")?;
    assert!(!app.screen().enabled("id:settings-open")?);
    app.answer_pick(Vec::new())?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "No file was selected; no tab was added.",
    )?;
    assert!(app.screen().enabled("id:settings-open")?);
    Ok(())
}

#[test]
fn settings_changes_do_not_touch_note_body_dirty_undo_or_active_tab() -> Result<(), String> {
    let base = fresh_base("note-isolation");
    prepare_existing_root(&base);
    let mut app = start_root_app(&base, next_generation_seed())?;
    authorize_existing_root(&mut app)?;
    new_note(&mut app, false)?;
    paste(&mut app, "one")?;
    app.type_text("id:note-editor", "!")?;
    assert_eq!(editor_text(&app), "one!");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    go_home(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "default", DEFAULT_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    app.press("id:settings-color-dark")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    app.press("id:settings-close")?;
    app.wait_for("id:page-home")?;
    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "one!");
    assert_eq!(memory_source(&app), "one!");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 2");
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    assert!(app.screen().enabled("id:note-undo")?);
    app.press("id:note-undo")?;
    assert_eq!(editor_text(&app), "one");
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 3");
    assert!(app.screen().enabled("id:note-redo")?);
    Ok(())
}

#[test]
fn root_recheck_stale_drops_settings_to_root_invalid_and_system() -> Result<(), String> {
    let base = fresh_base("root-recheck-stale");
    prepare_existing_root(&base);
    let mut app = start_root_app(&base, next_generation_seed())?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "default", DEFAULT_TEXT)?;
    app.press("id:settings-color-dark")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    app.press("id:settings-close")?;
    app.wait_for("id:page-home")?;
    let target = root_file(&base);
    let moved = base.join("moved");
    std::fs::rename(&target, &moved).expect("move root");
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.wait_for("id:root-recheck")?;
    app.press("id:root-recheck")?;
    app.wait_for("id:root-invalid-status")?;
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    open_settings(&mut app)?;
    wait_status(&mut app, "root-invalid", ROOT_INVALID_TEXT)?;
    assert_eq!(background_color(&app), Some(0xfbfaf6ff));
    assert!(!app.screen().enabled("id:settings-color-light")?);
    Ok(())
}
