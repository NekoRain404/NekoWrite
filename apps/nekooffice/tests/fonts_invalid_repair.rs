#![cfg(target_os = "linux")]
#![allow(dead_code)]

use nekooffice_app::AppProps;
use nekooffice_fonts::{CatalogOutcome, FamilyVerification, SystemCatalog};
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::settings::SettingsDocument;
use nsh_testing::Headless;

#[path = "settings_persist/fake.rs"]
mod fake;
#[path = "fonts_support/mod.rs"]
mod shared;
#[path = "settings_persist/support.rs"]
mod support;
use fake::ReadStep;
use shared::*;

fn document_value(document: &SettingsDocument) -> serde_json::Value {
    serde_json::from_slice(document.encode().unwrap().as_bytes()).unwrap()
}
fn written_value(fake: &fake::FakeSettingsPort, index: usize) -> serde_json::Value {
    serde_json::from_slice(fake.writes()[index].request.bytes.as_bytes()).unwrap()
}

#[test]
fn invalid_ui_font_then_choose_system_repairs_and_clears_invalid_domain() -> Result<(), String> {
    let bytes = br#"{
        "schema":1,
        "colorScheme":"light",
        "locale":"en",
        "uiFont":123,
        "cjkFontFamily":false,
        "sourceFont":"Keep Sans",
        "editorViewFont":"Keep View",
        "extra":{"keep":true},
        "fontFuture":"keep-unknown"
    }"#
    .to_vec();
    let port = ScriptedFontPort::new(
        vec![(
            None,
            CatalogOutcome::Complete(SystemCatalog {
                catalog: catalog(&[("System Sans", 400, false)]),
                skipped_files: 0,
            }),
        )],
        vec![(None, FamilyVerification::Verified)],
    );
    let (mut app, fake, _lease) = start_font_app(
        "font-invalid-system",
        port.clone(),
        Some(bytes),
        vec![write_ok(2, true), write_ok(3, true)],
    )?;
    reveal(&mut app, "id:settings-font-source-system")?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-font-source-bundled"))?
            .unwrap()
            .checked,
        Some(nsh_core::Checked::False),
        "invalid domain must not claim Bundled is selected"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-font-source-system"))?
            .unwrap()
            .checked,
        Some(nsh_core::Checked::False)
    );
    app.press("id:settings-font-source-system")?;
    wait_contains(&mut app, "id:settings-font-status", "Font preference saved")?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-font-source-system"))?
            .unwrap()
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-font-source-bundled"))?
            .unwrap()
            .checked,
        Some(nsh_core::Checked::False)
    );
    assert!(!view_text(&app, "id:settings-font-warning").contains("invalid"));
    assert_eq!(port.scans(), 1, "repaired valid System source must scan");
    assert_eq!(fake.write_count(), 1);
    let first = written_value(&fake, 0);
    assert_eq!(first["fontSource"], "system");
    assert!(
        first["uiFont"].is_null(),
        "invalid role is repaired to null"
    );
    assert!(
        first["cjkFontFamily"].is_null(),
        "invalid CJK role is repaired to null"
    );
    assert_eq!(first["sourceFont"], "Keep Sans");
    assert_eq!(first["editorViewFont"], "Keep View");
    assert_eq!(first["colorScheme"], "light");
    assert_eq!(first["locale"], "en");
    assert_eq!(first["extra"]["keep"], true);
    assert_eq!(first["fontFuture"], "keep-unknown");

    choose_family(&mut app, "id:settings-font-ui-family", "System Sans")?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Using selected font “System Sans”.",
    )?;
    wait_contains(&mut app, "id:settings-font-status", "Font preference saved")?;
    assert_eq!(port.verifies(), 1);
    assert_eq!(fake.write_count(), 2);
    let second = written_value(&fake, 1);
    assert_eq!(second["fontSource"], "system");
    assert_eq!(second["uiFont"], "System Sans");
    assert!(second["cjkFontFamily"].is_null());
    assert_eq!(second["sourceFont"], "Keep Sans");
    assert_eq!(second["extra"]["keep"], true);
    Ok(())
}

#[test]
fn invalid_role_then_choose_default_clears_invalid_role_and_invalid_source() -> Result<(), String> {
    let bytes = br#"{
        "schema":1,
        "colorScheme":"light",
        "fontSource":123,
        "uiFont":123,
        "sourceFont":"Keep Sans",
        "extra":{"keep":true}
    }"#
    .to_vec();
    let port = ScriptedFontPort::new(vec![], vec![]);
    let (mut app, fake, _lease) = start_font_app(
        "font-invalid-default",
        port,
        Some(bytes),
        vec![write_ok(2, true)],
    )?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-font-ui-family-default"))?
            .unwrap()
            .checked,
        Some(nsh_core::Checked::False),
        "invalid role must not look selected before explicit Default"
    );
    reveal(&mut app, "id:settings-font-ui-family-default")?;
    app.press("id:settings-font-ui-family-default")?;
    wait_contains(&mut app, "id:settings-font-status", "Font preference saved")?;
    assert!(!view_text(&app, "id:settings-font-warning").contains("invalid"));
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-font-ui-family-default"))?
            .unwrap()
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-font-source-bundled"))?
            .unwrap()
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert_eq!(fake.write_count(), 1);
    let written = written_value(&fake, 0);
    assert_eq!(written["fontSource"], "bundled");
    assert!(written["uiFont"].is_null());
    assert_eq!(written["sourceFont"], "Keep Sans");
    assert_eq!(written["colorScheme"], "light");
    assert_eq!(written["extra"]["keep"], true);
    let decoded = SettingsDocument::decode(fake.writes()[0].request.bytes.as_bytes()).unwrap();
    let (state, preference) = decoded.font_preference_state();
    assert_eq!(
        state,
        nekooffice_fonts::FontPreferenceState::Valid,
        "the repaired fragment must decode as a valid font domain"
    );
    assert_eq!(preference.ui, None);
    assert_eq!(preference.source_view.unwrap().as_str(), "Keep Sans");
    let _ = document_value(&decoded);
    Ok(())
}
