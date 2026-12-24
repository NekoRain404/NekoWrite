#![cfg(target_os = "linux")]
#![allow(dead_code)]
use std::sync::atomic::Ordering;

use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_fonts::{CatalogOutcome, FamilyVerification, FontFamilyName, SystemCatalog};
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::settings::SettingsDocument;
use nsh_engine::Points;
use nsh_testing::Headless;

#[path = "settings_persist/fake.rs"]
mod fake;
#[path = "fonts_support/mod.rs"]
mod shared;
#[path = "settings_persist/support.rs"]
mod support;
use fake::{Gate, ReadStep, WriteReply, WriteStep};
use shared::*;

#[test]
fn panel_is_preview_only_bundled_disabled_and_never_scans_system_by_default() -> Result<(), String>
{
    let port = ScriptedFontPort::new(vec![], vec![]);
    let (app, fake, _lease) = start_font_app("font-static", port.clone(), None, vec![])?;
    assert_eq!(
        port.scans(),
        0,
        "Bundled startup must not scan system fonts"
    );
    assert_eq!(view_text(&app, "id:settings-font-title"), "Fonts");
    assert_eq!(
        view_text(&app, "id:settings-font-preview-only"),
        "Preview only — these preferences do not change app views yet."
    );
    assert!(
        view_text(&app, "id:settings-font-warning")
            .contains("Bundled Noto CJK fonts are not packaged in this build.")
    );
    assert!(
        app.screen()
            .accessibility(Some("id:settings-font-source-bundled"))?
            .unwrap()
            .disabled
    );
    assert_eq!(
        view_text(&app, "id:settings-font-ui-applied"),
        "Using platform default font."
    );
    assert_eq!(
        view_text(&app, "id:settings-font-cjk-applied"),
        "Default CJK font family: platform default"
    );
    for id in [
        "settings-font-preview-ui",
        "settings-font-preview-src",
        "settings-font-preview-view",
    ] {
        assert_eq!(
            view_text(&app, id),
            "Font preview unavailable for this platform."
        );
        let node = app
            .screen()
            .accessibility(Some(&format!("id:{id}")))?
            .unwrap();
        assert_eq!(node.name, "Font preview unavailable for this platform.");
    }
    let group = app
        .screen()
        .accessibility(Some("id:settings-font-source-group"))?
        .unwrap();
    assert_eq!(group.name, "Font source");
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-font-ui-family-default"))?
            .unwrap()
            .name,
        "Default"
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-font-view-family-default"))?
            .unwrap()
            .name,
        "Follow view default"
    );
    assert!(!std::hint::black_box(
        nekooffice_app::fonts::SYSTEM_PREVIEW_VERIFIED
    ));
    assert_eq!(fake.write_count(), 0);
    Ok(())
}

fn write_ok(seed: u64, replaced: bool) -> WriteStep {
    if replaced {
        save_step(WriteReply::Replaced(fake::baseline(seed)))
    } else {
        save_step(WriteReply::Created(fake::baseline(seed)))
    }
}

fn reveal(app: &mut Headless, selector: &str) -> Result<(), String> {
    for _ in 0..40 {
        if let Some(layout) = app.screen().layout(selector)?
            && !layout.hidden
            && !layout.clipped
        {
            return Ok(());
        }
        app.scroll("id:settings-scroll", Points(60.0))?;
    }
    Err(format!("{selector} never became visible"))
}

fn choose_family(app: &mut Headless, control_id: &str, name: &str) -> Result<(), String> {
    reveal(app, control_id)?;
    app.press(control_id)?;
    let option = format!("role:option[{}]", title(name));
    app.wait_for(&option)?;
    app.press(&option)?;
    app.wait_for_gone("role:listbox", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn explicit_system_is_the_only_scan_and_family_selection_is_verified_and_persisted()
-> Result<(), String> {
    let port = ScriptedFontPort::new(
        vec![(
            None,
            CatalogOutcome::Complete(SystemCatalog {
                catalog: catalog(&[("System Sans", 400, false), ("System Mono", 400, true)]),
                skipped_files: 0,
            }),
        )],
        vec![(None, FamilyVerification::Verified)],
    );
    let (mut app, fake, _lease) = start_font_app(
        "font-select",
        port.clone(),
        None,
        vec![write_ok(2, false), write_ok(3, true)],
    )?;
    reveal(&mut app, "id:settings-font-source-system")?;
    app.press("id:settings-font-source-system")?;
    wait_contains(&mut app, "id:settings-font-status", "Font preference saved")?;
    assert_eq!(port.scans(), 1);
    choose_family(&mut app, "id:settings-font-ui-family", "System Sans")?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Using selected font “System Sans”.",
    )?;
    wait_contains(&mut app, "id:settings-font-status", "Font preference saved")?;
    assert_eq!(port.verifies(), 1);
    assert_eq!(fake.write_count(), 2);
    let doc = SettingsDocument::decode(fake.writes()[1].request.bytes.as_bytes()).unwrap();
    let (state, pref) = doc.font_preference_state();
    assert_eq!(state, nekooffice_fonts::FontPreferenceState::Valid);
    assert_eq!(pref.source, nekooffice_fonts::FontSource::System);
    assert_eq!(pref.ui.unwrap().as_str(), "System Sans");
    assert_eq!(pref.source_view, None);
    assert_eq!(pref.editor_view, None);
    Ok(())
}

#[test]
fn persisted_missing_system_family_falls_back_without_verification_or_rewriting_choice()
-> Result<(), String> {
    let document = SettingsDocument::default()
        .font_field(
            nekooffice_fonts::FontField::Source,
            nekooffice_fonts::FontFieldValue::Source(nekooffice_fonts::FontSource::System),
        )
        .font_field(
            nekooffice_fonts::FontField::Ui,
            nekooffice_fonts::FontFieldValue::Family(Some(
                FontFamilyName::parse("Gone Sans").unwrap(),
            )),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let port = ScriptedFontPort::new(
        vec![(
            None,
            CatalogOutcome::Complete(SystemCatalog {
                catalog: catalog(&[("System Sans", 400, false)]),
                skipped_files: 0,
            }),
        )],
        vec![],
    );
    let (mut app, fake, _lease) =
        start_font_app("font-missing", port.clone(), Some(document), vec![])?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Selected font “Gone Sans” is unavailable. Showing the platform default. Your choice was kept.",
    )?;
    assert_eq!(port.scans(), 1, "persisted System source scans at startup");
    assert_eq!(
        port.verifies(),
        0,
        "a family absent from the scanned catalog needs no verification"
    );
    assert_eq!(fake.write_count(), 0);
    Ok(())
}

#[test]
fn refresh_after_removal_keeps_choice_and_shows_deterministic_fallback() -> Result<(), String> {
    let document = SettingsDocument::default()
        .font_field(
            nekooffice_fonts::FontField::Source,
            nekooffice_fonts::FontFieldValue::Source(nekooffice_fonts::FontSource::System),
        )
        .font_field(
            nekooffice_fonts::FontField::Ui,
            nekooffice_fonts::FontFieldValue::Family(Some(
                FontFamilyName::parse("System Sans").unwrap(),
            )),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let port = ScriptedFontPort::new(
        vec![
            (
                None,
                CatalogOutcome::Complete(SystemCatalog {
                    catalog: catalog(&[("System Sans", 400, false)]),
                    skipped_files: 0,
                }),
            ),
            (
                None,
                CatalogOutcome::Complete(SystemCatalog {
                    catalog: catalog(&[("Other Sans", 400, false)]),
                    skipped_files: 0,
                }),
            ),
        ],
        vec![(None, FamilyVerification::Verified)],
    );
    let (mut app, fake, _lease) =
        start_font_app("font-removal", port.clone(), Some(document), vec![])?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Using selected font “System Sans”.",
    )?;
    reveal(&mut app, "id:settings-font-refresh")?;
    app.press("id:settings-font-refresh")?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Selected font “System Sans” is unavailable. Showing the platform default. Your choice was kept.",
    )?;
    assert_eq!(port.scans(), 2);
    assert_eq!(
        fake.write_count(),
        0,
        "fallback is never written back as preference"
    );
    Ok(())
}

#[test]
fn late_old_scan_cannot_replace_the_newer_refresh_result() -> Result<(), String> {
    let old_gate = Gate::new();
    let mut port = ScriptedFontPort::new(
        vec![
            (
                Some(old_gate.clone()),
                CatalogOutcome::Complete(SystemCatalog {
                    catalog: catalog(&[("Old Sans", 400, false)]),
                    skipped_files: 0,
                }),
            ),
            (
                None,
                CatalogOutcome::Complete(SystemCatalog {
                    catalog: catalog(&[("New Sans", 400, false)]),
                    skipped_files: 0,
                }),
            ),
        ],
        vec![],
    );
    port.honor_cancel = false;
    let document = SettingsDocument::default()
        .font_field(
            nekooffice_fonts::FontField::Source,
            nekooffice_fonts::FontFieldValue::Source(nekooffice_fonts::FontSource::System),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let (mut app, _fake, _lease) =
        start_font_app("font-late-scan", port.clone(), Some(document), vec![])?;
    assert!(
        old_gate.wait_entered(Duration::from_secs(3)),
        "first scan entered"
    );
    reveal(&mut app, "id:settings-font-refresh")?;
    app.press("id:settings-font-refresh")?;
    reveal(&mut app, "id:settings-font-ui-family")?;
    app.press("id:settings-font-ui-family")?;
    let new_option = format!("role:option[{}]", title("New Sans"));
    app.wait_for(&new_option)?;
    assert!(
        !app.screen()
            .matches(&format!("role:option[{}]", title("Old Sans")))?
    );
    old_gate.release();
    for _ in 0..5 {
        app.next_change(Duration::from_millis(20))?;
    }
    assert!(
        !app.screen()
            .matches(&format!("role:option[{}]", title("Old Sans")))?,
        "late scan result must be ignored"
    );
    assert!(port.cancelled_seen.load(Ordering::SeqCst) >= 1);
    assert_eq!(port.scans(), 2);
    Ok(())
}

#[test]
fn late_older_verification_cannot_override_newer_verified_family() -> Result<(), String> {
    let old_gate = Gate::new();
    let mut port = ScriptedFontPort::new(
        vec![(
            None,
            CatalogOutcome::Complete(SystemCatalog {
                catalog: catalog(&[("First Sans", 400, false), ("Second Sans", 400, false)]),
                skipped_files: 0,
            }),
        )],
        vec![
            (Some(old_gate.clone()), FamilyVerification::Verified),
            (None, FamilyVerification::Verified),
        ],
    );
    port.honor_cancel = false;
    let document = SettingsDocument::default()
        .font_field(
            nekooffice_fonts::FontField::Source,
            nekooffice_fonts::FontFieldValue::Source(nekooffice_fonts::FontSource::System),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let (mut app, _fake, _lease) = start_font_app(
        "font-late-verify",
        port.clone(),
        Some(document),
        vec![write_ok(2, true), write_ok(3, true)],
    )?;
    reveal(&mut app, "id:settings-font-ui-family")?;
    app.press("id:settings-font-ui-family")?;
    let first = format!("role:option[{}]", title("First Sans"));
    app.wait_for(&first)?;
    app.press(&first)?;
    assert!(
        old_gate.wait_entered(Duration::from_secs(3)),
        "first verification entered"
    );
    assert_eq!(
        view_text(&app, "id:settings-font-ui-applied"),
        "Using platform default font.",
        "pending First Sans must not replace committed applied font"
    );
    choose_family(&mut app, "id:settings-font-ui-family", "Second Sans")?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Using selected font “Second Sans”.",
    )?;
    old_gate.release();
    for _ in 0..5 {
        app.next_change(Duration::from_millis(20))?;
    }
    assert!(
        view_text(&app, "id:settings-font-ui-applied").contains("Second Sans"),
        "late verification must not apply First Sans"
    );
    assert!(port.cancelled_seen.load(Ordering::SeqCst) >= 1);
    Ok(())
}

#[test]
fn save_failure_is_session_preview_only_and_retry_persists_latest_choice() -> Result<(), String> {
    let port = ScriptedFontPort::new(
        vec![(
            None,
            CatalogOutcome::Complete(SystemCatalog {
                catalog: catalog(&[("System Sans", 400, false)]),
                skipped_files: 0,
            }),
        )],
        vec![],
    );
    let (mut app, fake, _lease) = start_font_app(
        "font-write-failure",
        port,
        None,
        vec![
            save_step(WriteReply::Refused(
                nekooffice_platform::settings::SettingsFileRefusal::Unavailable,
            )),
            write_ok(2, false),
        ],
    )?;
    reveal(&mut app, "id:settings-font-source-system")?;
    app.press("id:settings-font-source-system")?;
    wait_contains(
        &mut app,
        "id:settings-font-status",
        "Saved for this session; preview only — not yet applied to app views.",
    )?;
    assert_eq!(
        view_text(&app, "id:settings-font-ui-applied"),
        "Using platform default font."
    );
    reveal(&mut app, "id:settings-font-retry")?;
    app.press("id:settings-font-retry")?;
    wait_contains(
        &mut app,
        "id:settings-font-status",
        "Font preference saved. Preview only — not yet applied to app views.",
    )?;
    assert_eq!(fake.write_count(), 2);
    let retried = SettingsDocument::decode(fake.writes()[1].request.bytes.as_bytes()).unwrap();
    assert_eq!(
        retried.font_preference_state().1.source,
        nekooffice_fonts::FontSource::System
    );
    Ok(())
}

#[test]
fn invalid_font_field_warns_without_breaking_panel_or_other_settings() -> Result<(), String> {
    let bytes =
        br#"{"schema":1,"colorScheme":"light","uiFont":"Bad,Family","extra":{"keep":1}}"#.to_vec();
    let port = ScriptedFontPort::new(vec![], vec![]);
    let (mut app, fake, _lease) = start_font_app("font-invalid", port, Some(bytes), vec![])?;
    reveal(&mut app, "id:settings-font-title")?;
    assert!(view_text(&app, "id:settings-font-warning").contains(
        "Saved font settings are invalid and were left unchanged. Using defaults for this session."
    ));
    assert_eq!(
        view_text(&app, "id:settings-font-ui-applied"),
        "Using platform default font."
    );
    assert_eq!(
        fake.write_count(),
        0,
        "invalid preference is never auto-rewritten"
    );
    Ok(())
}

#[test]
fn scan_worker_panic_is_visible_failure_and_keeps_last_verified_list() -> Result<(), String> {
    let port = ScriptedFontPort::new(
        vec![
            (
                None,
                CatalogOutcome::Complete(SystemCatalog {
                    catalog: catalog(&[("System Sans", 400, false)]),
                    skipped_files: 0,
                }),
            ),
            (
                None,
                CatalogOutcome::Complete(SystemCatalog {
                    catalog: catalog(&[]),
                    skipped_files: 0,
                }),
            ),
        ],
        vec![(None, FamilyVerification::Verified)],
    );
    port.panic_scan_at(1);
    let document = SettingsDocument::default()
        .font_field(
            nekooffice_fonts::FontField::Source,
            nekooffice_fonts::FontFieldValue::Source(nekooffice_fonts::FontSource::System),
        )
        .font_field(
            nekooffice_fonts::FontField::Ui,
            nekooffice_fonts::FontFieldValue::Family(Some(
                FontFamilyName::parse("System Sans").unwrap(),
            )),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let (mut app, fake, _lease) =
        start_font_app("font-scan-panic", port.clone(), Some(document), vec![])?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Using selected font “System Sans”.",
    )?;
    reveal(&mut app, "id:settings-font-refresh")?;
    app.press("id:settings-font-refresh")?;
    wait_contains(
        &mut app,
        "id:settings-font-status",
        "System fonts could not be read. Keeping the last verified list.",
    )?;
    assert_eq!(
        view_text(&app, "id:settings-font-ui-applied"),
        "Using selected font “System Sans”."
    );
    assert_eq!(port.scans(), 2);
    assert_eq!(fake.write_count(), 0);
    Ok(())
}

#[test]
fn verify_worker_panic_fails_closed_without_stuck_checking_and_recovers() -> Result<(), String> {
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
    port.panic_verify_at(0);
    let document = SettingsDocument::default()
        .font_field(
            nekooffice_fonts::FontField::Source,
            nekooffice_fonts::FontFieldValue::Source(nekooffice_fonts::FontSource::System),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let (mut app, _fake, _lease) = start_font_app(
        "font-verify-panic",
        port.clone(),
        Some(document),
        vec![write_ok(2, true), write_ok(3, true)],
    )?;
    choose_family(&mut app, "id:settings-font-ui-family", "First Sans")?;
    wait_contains(
        &mut app,
        "id:settings-font-status",
        "System fonts could not be verified.",
    )?;
    assert_eq!(
        view_text(&app, "id:settings-font-ui-applied"),
        "Using platform default font.",
        "panic must not publish the unverified family"
    );
    assert!(!view_text(&app, "id:settings-font-status").contains("Checking whether"));
    choose_family(&mut app, "id:settings-font-ui-family", "Second Sans")?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Using selected font “Second Sans”.",
    )?;
    assert_eq!(port.verifies(), 2);
    Ok(())
}

#[test]
fn stale_scan_panic_after_newer_refresh_is_ignored() -> Result<(), String> {
    let old_gate = Gate::new();
    let port = ScriptedFontPort::new(
        vec![
            (
                Some(old_gate.clone()),
                CatalogOutcome::Complete(SystemCatalog {
                    catalog: catalog(&[("Old Sans", 400, false)]),
                    skipped_files: 0,
                }),
            ),
            (
                None,
                CatalogOutcome::Complete(SystemCatalog {
                    catalog: catalog(&[("New Sans", 400, false)]),
                    skipped_files: 0,
                }),
            ),
        ],
        vec![],
    );
    port.panic_scan_at(0);
    let document = SettingsDocument::default()
        .font_field(
            nekooffice_fonts::FontField::Source,
            nekooffice_fonts::FontFieldValue::Source(nekooffice_fonts::FontSource::System),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let (mut app, _fake, _lease) =
        start_font_app("font-stale-panic", port.clone(), Some(document), vec![])?;
    assert!(old_gate.wait_entered(Duration::from_secs(3)));
    reveal(&mut app, "id:settings-font-refresh")?;
    app.press("id:settings-font-refresh")?;
    choose_family(&mut app, "id:settings-font-ui-family", "New Sans")?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Using selected font “New Sans”.",
    )?;
    old_gate.release();
    for _ in 0..5 {
        app.next_change(Duration::from_millis(20))?;
    }
    assert_eq!(
        view_text(&app, "id:settings-font-ui-applied"),
        "Using selected font “New Sans”."
    );
    assert!(!view_text(&app, "id:settings-font-status").contains("could not be read"));
    Ok(())
}

#[test]
fn future_font_source_uses_frozen_copy_and_blocks_every_font_edit() -> Result<(), String> {
    let bytes = br#"{"schema":1,"fontSource":"future-v9","x":1}"#.to_vec();
    let port = ScriptedFontPort::new(vec![], vec![]);
    let (mut app, fake, _lease) = start_font_app("font-future", port, Some(bytes), vec![])?;
    reveal(&mut app, "id:settings-font-title")?;
    assert!(
        view_text(&app, "id:settings-font-warning").contains(
            "Saved font settings use a newer format. Fonts are read-only in this version."
        )
    );
    for id in [
        "settings-font-source-bundled",
        "settings-font-source-system",
        "settings-font-cjk-family-default",
        "settings-font-ui-family-default",
    ] {
        assert!(
            app.screen().accessibility(Some(id))?.unwrap().disabled,
            "{id} must be read-only for a future source"
        );
    }
    assert_eq!(fake.write_count(), 0);
    Ok(())
}

#[test]
fn verified_a_stays_applied_while_b_is_checking_then_switches_when_b_is_verified()
-> Result<(), String> {
    let second_gate = Gate::new();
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
            (Some(second_gate.clone()), FamilyVerification::Verified),
        ],
    );
    let document = SettingsDocument::default()
        .font_field(
            nekooffice_fonts::FontField::Source,
            nekooffice_fonts::FontFieldValue::Source(nekooffice_fonts::FontSource::System),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let (mut app, _fake, _lease) = start_font_app(
        "font-a-to-b",
        port.clone(),
        Some(document),
        vec![write_ok(2, true), write_ok(3, true)],
    )?;
    choose_family(&mut app, "id:settings-font-ui-family", "First Sans")?;
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Using selected font “First Sans”.",
    )?;
    reveal(&mut app, "id:settings-font-ui-family")?;
    app.press("id:settings-font-ui-family")?;
    let second = format!("role:option[{}]", title("Second Sans"));
    app.wait_for(&second)?;
    app.press(&second)?;
    assert!(second_gate.wait_entered(Duration::from_secs(3)));
    assert_eq!(
        view_text(&app, "id:settings-font-ui-applied"),
        "Using selected font “First Sans”.",
        "checking B must keep committed A applied without a generation change"
    );
    assert!(view_text(&app, "id:settings-font-status").contains("Checking whether “Second Sans”"));
    second_gate.release();
    wait_contains(
        &mut app,
        "id:settings-font-ui-applied",
        "Using selected font “Second Sans”.",
    )?;
    assert_eq!(port.verifies(), 2);
    Ok(())
}

#[test]
fn unauthorized_cancelled_outcome_on_current_ticket_fails_visibly() -> Result<(), String> {
    let port = ScriptedFontPort::new(vec![(None, CatalogOutcome::Cancelled)], vec![]);
    let document = SettingsDocument::default()
        .font_field(
            nekooffice_fonts::FontField::Source,
            nekooffice_fonts::FontFieldValue::Source(nekooffice_fonts::FontSource::System),
        )
        .encode()
        .unwrap()
        .into_bytes();
    let (mut app, _fake, _lease) =
        start_font_app("font-illegal-cancel", port, Some(document), vec![])?;
    wait_contains(
        &mut app,
        "id:settings-font-status",
        "System fonts could not be read.",
    )?;
    assert!(!view_text(&app, "id:settings-font-status").contains("Loading"));
    Ok(())
}
