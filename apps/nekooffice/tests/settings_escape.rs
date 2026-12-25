//! NKO-101/123 Settings Escape slice: precedence, deferred focus and writes.

#![cfg(target_os = "linux")]
#![allow(dead_code)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_fonts::SystemCatalog;
use nekooffice_fonts::{CatalogOutcome, FamilyVerification, FontField, FontFieldValue, FontSource};
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::settings::{SettingsDocument, SettingsFileRefusal};
use nsh_core::PasteEvent;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "settings_persist/fake.rs"]
mod fake;
#[path = "fonts_support/mod.rs"]
mod fonts;
#[path = "settings_persist/support.rs"]
mod support;

use fake::{
    FakeLease, FakeSettingsPort, Gate, ReadStep, ReleaseOnDrop, WriteReply, WriteStep, baseline,
};
use fonts::{FontDocumentExt, ScriptedFontPort, catalog, reveal, start_font_app};
use support::*;

fn authorized_fake_app(
    tag: &str,
    reads: Vec<ReadStep>,
    writes: Vec<WriteStep>,
) -> Result<(Headless, FakeSettingsPort, FakeLease), String> {
    let base = fresh_base(tag);
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let fake = FakeSettingsPort::new(reads, writes);
    let lease = fake.install(seed + 1);
    let mut app = start_root_app(&base, seed)?;
    authorize_existing_root(&mut app)?;
    Ok((app, fake, lease))
}

fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}

fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

fn go_home(app: &mut Headless) -> Result<(), String> {
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

fn reopen_with_focus(app: &mut Headless) -> Result<(), String> {
    app.press_key("space")?;
    app.wait_for("id:settings-panel")?;
    Ok(())
}

fn wait_gone(app: &mut Headless, selector: &str) -> Result<(), String> {
    app.wait_for_gone(selector, Duration::from_secs(2))
}

#[test]
fn esc_closes_settings_returns_focus_and_close_button_share_path() -> Result<(), String> {
    let (mut app, fake, _lease) = authorized_fake_app("esc-basic", vec![initial_system()], vec![])?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;

    app.press_key("escape")?;
    wait_gone(&mut app, "id:settings-panel")?;
    assert!(present(&app, "id:page-home")?);
    assert_eq!(fake.write_count(), 0, "Escape must not write settings");

    // A second Escape is a no-op, and focus stayed on the Home opener.
    app.press_key("escape")?;
    app.wait_for("id:page-home")?;
    assert!(!present(&app, "id:settings-panel")?);
    reopen_with_focus(&mut app)?;

    // The Close button uses the same deferred focus return.
    app.press("id:settings-close")?;
    wait_gone(&mut app, "id:settings-panel")?;
    reopen_with_focus(&mut app)?;
    assert_eq!(fake.write_count(), 0);
    Ok(())
}

#[test]
fn held_escape_closes_once_without_reopen_or_repeat_dispatch() -> Result<(), String> {
    let (mut app, fake, _lease) = authorized_fake_app("esc-hold", vec![initial_system()], vec![])?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;

    // hold_key sends the native press and auto-repeat frames. The binding is
    // repeat:false, so only the first Escape may close Settings.
    app.hold_key("escape", 5)?;
    wait_gone(&mut app, "id:settings-panel")?;
    for _ in 0..3 {
        app.next_change(Duration::from_millis(20))?;
        assert!(
            !present(&app, "id:settings-panel")?,
            "repeat frames must not reopen the panel"
        );
    }
    // Focus still returned to the Home opener and Escape was not toggling it.
    app.press_key("space")?;
    app.wait_for("id:settings-panel")?;
    assert_eq!(fake.write_count(), 0);
    Ok(())
}

#[test]
fn close_prompt_escape_cancels_prompt_settings_next_escape_closes_and_restores_focus()
-> Result<(), String> {
    let (mut app, fake, _lease) =
        authorized_fake_app("esc-close-prompt", vec![initial_system()], vec![])?;
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-md")?;
    app.wait_for("id:note-editor")?;
    paste(&mut app, "draft")?;
    go_home(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;

    // Closing the dirty background tab raises the close prompt over Settings.
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    // Hold Escape long enough to deliver repeat frames: the first cancels the
    // prompt, later frames must not reach Settings underneath it.
    app.hold_key("escape", 5)?;
    wait_gone(&mut app, "id:note-close-prompt")?;
    app.wait_for("id:settings-panel")?;
    for _ in 0..2 {
        app.next_change(Duration::from_millis(20))?;
        assert!(
            present(&app, "id:settings-panel")?,
            "repeat Escape must not close Settings after cancelling the prompt"
        );
    }
    assert!(present(&app, "id:note-tab-1")?);
    assert_eq!(fake.write_count(), 0);

    // The next separate Escape closes Settings and returns focus to its opener.
    app.press_key("escape")?;
    wait_gone(&mut app, "id:settings-panel")?;
    reopen_with_focus(&mut app)?;
    app.press_key("escape")?;
    wait_gone(&mut app, "id:settings-panel")?;
    assert_eq!(fake.write_count(), 0);
    Ok(())
}

fn write_settings_file(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("write settings");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).expect("settings mode");
}

#[test]
fn escape_leaves_real_settings_bytes_unchanged() -> Result<(), String> {
    let base = fresh_base("esc-real-bytes");
    prepare_existing_root(&base);
    let path = settings_path(&base);
    let original = br#"{"schema":1,"colorScheme":"dark","preserved":true}"#;
    write_settings_file(&path, original);
    let mut app = start_root_app(&base, next_generation_seed())?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    let before = std::fs::read(&path).expect("read settings before");
    assert_eq!(before, original);

    app.press_key("escape")?;
    wait_gone(&mut app, "id:settings-panel")?;
    let after = std::fs::read(&path).expect("read settings after");
    assert_eq!(after, before, "Escape must not rewrite settings.json");
    Ok(())
}

#[test]
fn location_and_verified_root_panels_are_not_settings_dismissals() -> Result<(), String> {
    let base = fresh_base("esc-location");
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let mut app = start_root_app(&base, seed)?;
    app.wait_for("id:page-home")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.press_key("escape")?;
    app.wait_for("id:data-location-panel")?;
    app.press("id:verify-verified-root")?;
    app.wait_for("id:verified-root-confirm-panel")?;
    app.press_key("escape")?;
    app.wait_for("id:verified-root-confirm-panel")?;
    app.press("id:verified-root-confirm-cancel")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!present(&app, "id:settings-panel")?);
    Ok(())
}

#[test]
fn gated_settings_write_survives_escape_and_reopens_settled() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let (mut app, fake, _lease) = authorized_fake_app(
        "esc-write-success",
        vec![initial_system()],
        vec![WriteStep {
            gate: Some(gate.clone()),
            reply: WriteReply::Created(baseline(2)),
        }],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    let payload_before = fake.writes()[0].request.bytes.as_bytes().to_vec();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&payload_before).expect("json")["colorScheme"],
        "light"
    );

    app.press_key("escape")?;
    wait_gone(&mut app, "id:settings-panel")?;
    assert_eq!(fake.write_count(), 1, "Escape must not issue another write");
    assert_eq!(
        fake.writes()[0].request.bytes.as_bytes(),
        payload_before.as_slice()
    );
    gate.release();
    reopen_with_focus(&mut app)?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(fake.write_count(), 1);
    assert_eq!(
        fake.writes()[0].request.bytes.as_bytes(),
        payload_before.as_slice()
    );
    app.press_key("escape")?;
    wait_gone(&mut app, "id:settings-panel")?;
    Ok(())
}

#[test]
fn gated_write_failure_reopens_retry_without_escape_write() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let (mut app, fake, _lease) = authorized_fake_app(
        "esc-write-failure",
        vec![initial_system()],
        vec![
            WriteStep {
                gate: Some(gate.clone()),
                reply: WriteReply::Refused(SettingsFileRefusal::UnsafeTarget),
            },
            WriteStep::immediate(WriteReply::Created(baseline(2))),
        ],
    )?;
    open_settings(&mut app)?;
    wait_status(&mut app, "loaded", LOADED_TEXT)?;
    app.press("id:settings-color-light")?;
    wait_status(&mut app, "saving", SAVING_TEXT)?;
    assert!(fake.wait_writes(1, Duration::from_secs(5)));
    assert!(gate.wait_entered(Duration::from_secs(5)));
    let payload_before = fake.writes()[0].request.bytes.as_bytes().to_vec();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&payload_before).expect("json")["colorScheme"],
        "light"
    );

    app.press_key("escape")?;
    wait_gone(&mut app, "id:settings-panel")?;
    assert_eq!(fake.write_count(), 1);
    assert_eq!(
        fake.writes()[0].request.bytes.as_bytes(),
        payload_before.as_slice()
    );
    gate.release();
    reopen_with_focus(&mut app)?;
    wait_status(&mut app, "failed", FAILED_TEXT)?;
    assert!(present(&app, "id:settings-retry")?);
    assert_eq!(fake.write_count(), 1, "Escape added no write");

    app.press("id:settings-retry")?;
    wait_status(&mut app, "saved", SAVED_TEXT)?;
    assert_eq!(fake.write_count(), 2);
    assert_eq!(
        fake.writes()[1].request.bytes.as_bytes(),
        payload_before.as_slice(),
        "retry must resend the same pending settings payload"
    );
    Ok(())
}

#[test]
fn font_select_escape_closes_list_only_then_settings() -> Result<(), String> {
    let port = ScriptedFontPort::new(
        vec![(
            None,
            CatalogOutcome::Complete(SystemCatalog {
                catalog: catalog(&[("First Sans", 400, false), ("Second Sans", 400, false)]),
                skipped_files: 0,
            }),
        )],
        vec![
            (None, FamilyVerification::Verified),
            (None, FamilyVerification::Verified),
        ],
    );
    let document = SettingsDocument::default()
        .font_field(
            FontField::Source,
            FontFieldValue::Source(FontSource::System),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let (mut app, _fake, _lease) = start_font_app("esc-select", port, Some(document), vec![])?;
    app.wait_for("id:settings-panel")?;
    reveal(&mut app, "id:settings-font-ui-family")?;
    app.press("id:settings-font-ui-family")?;
    app.wait_for("role:listbox")?;

    app.press_key("escape")?;
    wait_gone(&mut app, "role:listbox")?;
    assert!(
        present(&app, "id:settings-panel")?,
        "the first Escape belongs to the list"
    );
    app.press_key("escape")?;
    wait_gone(&mut app, "id:settings-panel")?;
    Ok(())
}

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn start_headless(props: AppProps) -> Result<Headless, String> {
    let props = props.with_system_locale_port(Arc::new(support::FixedEnglishLocale));
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}
