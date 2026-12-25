use super::*;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{Message, MessageId, ResolvedCatalog};

fn res(locale: &str) -> ResolvedCatalog {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).expect("tag"))
        .expect("resolve")
}

fn copy(res: &ResolvedCatalog, id: MessageId) -> String {
    res.render(&Message::new(id)).expect("message")
}

fn signed_verifier_flow(locale: &'static str, res: &ResolvedCatalog) -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::AllAbsent)));
    let mut app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale(locale)),
        960.0,
    )?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(
        &mut app,
        "id:create-verified-root",
        &copy(res, MessageId::VerifiedCreateEntry),
    )?;
    app.press("id:create-verified-root")?;
    wait_present(&mut app, "id:verified-root-confirm-title")?;
    for (selector, id) in [
        (
            "id:verified-root-confirm-title",
            MessageId::VerifiedConfirmCreateTitle,
        ),
        (
            "id:verified-root-confirm-impact",
            MessageId::VerifiedConfirmCreateImpact,
        ),
        (
            "id:verified-root-confirm",
            MessageId::VerifiedActionCreateAndUse,
        ),
        (
            "id:verified-root-confirm-cancel",
            MessageId::DataLocationCancel,
        ),
    ] {
        wait_text(&mut app, selector, &copy(res, id))?;
    }
    assert_eq!(
        view_text(&app, "id:verified-root-confirm-target"),
        format!("{LEGACY_BASE}/{NEW_ID}")
    );
    wait_text(&mut app, &status(NEW_ID), "absent")?;
    assert_eq!(
        view_text(&app, &format!("id:data-location-path-{NEW_ID}")),
        format!("{LEGACY_BASE}/{NEW_ID}")
    );
    app.press("id:verified-root-confirm-cancel")?;
    wait_present(&mut app, "id:create-verified-root")?;

    prepare_verify_fixture(locale, res)
}

fn prepare_verify_fixture(locale: &'static str, res: &ResolvedCatalog) -> Result<(), String> {
    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::NewPresent)));
    let mut app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale(locale)),
        960.0,
    )?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(
        &mut app,
        &status(NEW_ID),
        &copy(res, MessageId::DataLocationStatusPresentUnverified),
    )?;
    wait_text(
        &mut app,
        "id:verify-verified-root",
        &copy(res, MessageId::VerifiedVerifyEntry),
    )?;
    app.press("id:verify-verified-root")?;
    wait_present(&mut app, "id:verified-root-confirm-title")?;
    for (selector, id) in [
        (
            "id:verified-root-confirm-title",
            MessageId::VerifiedConfirmVerifyTitle,
        ),
        (
            "id:verified-root-confirm-impact",
            MessageId::VerifiedConfirmVerifyImpact,
        ),
        (
            "id:verified-root-confirm",
            MessageId::VerifiedActionVerifyAndUse,
        ),
        (
            "id:verified-root-confirm-cancel",
            MessageId::DataLocationCancel,
        ),
    ] {
        wait_text(&mut app, selector, &copy(res, id))?;
    }
    assert_eq!(
        view_text(&app, "id:verified-root-confirm-target"),
        format!("{LEGACY_BASE}/{NEW_ID}")
    );
    wait_text(&mut app, &status(NEW_ID), "present-unverified")?;
    app.press("id:verified-root-confirm-cancel")?;
    wait_present(&mut app, "id:verify-verified-root")?;
    Ok(())
}

#[test]
fn ja_and_zh_cn_verified_entries_and_confirm_are_localized_with_english_rows() -> Result<(), String>
{
    for locale in ["ja", "zh-CN"] {
        signed_verifier_flow(locale, &res(locale))?;
    }
    Ok(())
}

#[test]
fn check_live_switch_updates_both_verified_entries() -> Result<(), String> {
    let en = res("en");
    let ja = res("ja");
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::AllAbsent)));
    let mut app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(MutableLocale {
            tag: tag.clone(),
            calls: calls.clone(),
        }),
        960.0,
    )?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(
        &mut app,
        "id:create-verified-root",
        &copy(&en, MessageId::VerifiedCreateEntry),
    )?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:create-verified-root",
        &copy(&ja, MessageId::VerifiedCreateEntry),
    )?;
    assert_eq!(
        view_text(&app, &status(NEW_ID)),
        copy(&ja, MessageId::DataLocationStatusAbsent)
    );

    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::NewPresent)));
    let mut app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(MutableLocale {
            tag: tag.clone(),
            calls,
        }),
        960.0,
    )?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(
        &mut app,
        "id:verify-verified-root",
        &copy(&en, MessageId::VerifiedVerifyEntry),
    )?;
    switch_to(&tag, &mut app, "ja")?;
    wait_text(
        &mut app,
        "id:verify-verified-root",
        &copy(&ja, MessageId::VerifiedVerifyEntry),
    )?;
    assert_eq!(
        view_text(&app, &status(NEW_ID)),
        copy(&ja, MessageId::DataLocationStatusPresentUnverified)
    );
    Ok(())
}
