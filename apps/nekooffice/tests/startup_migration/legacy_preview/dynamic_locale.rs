use super::support::*;
use super::wait_present;
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId, ResolvedCatalog};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};

struct FixedLocale(&'static str);

impl SystemLocalePort for FixedLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![LanguageTag::parse(self.0).expect("tag")])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct MutableLocale {
    tag: Arc<Mutex<String>>,
    calls: Arc<AtomicUsize>,
}

impl SystemLocalePort for MutableLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let tag = self.tag.lock().expect("tag").clone();
        SystemLocaleRead::Candidates(vec![LanguageTag::parse(&tag).expect("tag")])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

fn res(locale: &str) -> ResolvedCatalog {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).expect("tag"))
        .expect("resolve")
}

fn copy(res: &ResolvedCatalog, id: MessageId) -> String {
    res.render(&Message::new(id)).expect("message")
}

fn render_arg(res: &ResolvedCatalog, id: MessageId, name: &'static str, value: &str) -> String {
    res.render(&Message::with_text(id, name, value))
        .expect("message")
}

fn count_text(res: &ResolvedCatalog, count: usize, truncated: bool) -> String {
    let id = if truncated {
        MessageId::LegacyPreviewCountTruncated
    } else {
        MessageId::LegacyPreviewCount
    };
    render_arg(res, id, "count", &count.to_string())
}

fn types_text(res: &ResolvedCatalog, counts: [usize; 8]) -> String {
    let values = counts.map(|count| count.to_string());
    res.render(&Message::with_texts(
        MessageId::LegacyPreviewTypes,
        &[
            ("directories", values[0].as_str()),
            ("regular_files", values[1].as_str()),
            ("symlinks", values[2].as_str()),
            ("fifos", values[3].as_str()),
            ("sockets", values[4].as_str()),
            ("block_devices", values[5].as_str()),
            ("character_devices", values[6].as_str()),
            ("unknown", values[7].as_str()),
        ],
    ))
    .expect("message")
}

fn wait_id(
    app: &mut Headless,
    selector: &str,
    res: &ResolvedCatalog,
    id: MessageId,
) -> Result<(), String> {
    wait_text(app, selector, &copy(res, id))
}

fn all_kinds_listing() -> nekooffice_migration::RootInventoryListing {
    listing(
        vec![
            special(
                b"blk",
                nekooffice_migration::RootInventoryEntryKind::BlockDevice,
            ),
            special(
                b"chr",
                nekooffice_migration::RootInventoryEntryKind::CharacterDevice,
            ),
            directory(b"dir"),
            regular(b"file.txt", 10),
            special(
                b"link",
                nekooffice_migration::RootInventoryEntryKind::Symlink,
            ),
            special(b"pipe", nekooffice_migration::RootInventoryEntryKind::Fifo),
            special(
                b"sock",
                nekooffice_migration::RootInventoryEntryKind::Socket,
            ),
            special(
                b"unk",
                nekooffice_migration::RootInventoryEntryKind::Unknown,
            ),
            regular(b"zfile", 5),
        ],
        None,
    )
}

fn switch_locale(app: &mut Headless, tag: &Arc<Mutex<String>>, locale: &str) -> Result<(), String> {
    *tag.lock().expect("tag") = locale.to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    Ok(())
}

fn assert_outcome_locale(
    app: &mut Headless,
    res: &ResolvedCatalog,
    expected_count: &str,
    expected_types: &str,
    expected_size: &str,
) -> Result<(), String> {
    wait_text(app, PREVIEW_COUNT, expected_count)?;
    wait_text(app, PREVIEW_TYPES, expected_types)?;
    wait_text(app, PREVIEW_SIZE, expected_size)?;
    for (selector, id) in [
        (PREVIEW_TITLE, MessageId::LegacyPreviewTitle),
        (PREVIEW_NOTE, MessageId::LegacyPreviewNote),
        (PREVIEW_BOUNDARY, MessageId::LegacyPreviewBoundary),
        (PREVIEW_CANCEL, MessageId::DataLocationCancel),
        (PREVIEW_RETRY, MessageId::DataLocationRetry),
        (PREVIEW_CLOSE, MessageId::Close),
    ] {
        wait_id(app, selector, res, id)?;
    }
    let kinds = [
        MessageId::LegacyPreviewEntryKindBlockDevice,
        MessageId::LegacyPreviewEntryKindCharacterDevice,
        MessageId::LegacyPreviewEntryKindDirectory,
        MessageId::LegacyPreviewEntryKindRegularFile,
        MessageId::LegacyPreviewEntryKindSymlink,
        MessageId::LegacyPreviewEntryKindFifo,
        MessageId::LegacyPreviewEntryKindSocket,
        MessageId::LegacyPreviewEntryKindUnknown,
        MessageId::LegacyPreviewEntryKindRegularFile,
    ];
    for (index, id) in kinds.iter().enumerate() {
        wait_text(
            app,
            &format!("id:legacy-preview-entry-type-{index}"),
            &copy(res, *id),
        )?;
        let expected_size = if index == 3 {
            render_arg(res, MessageId::LegacyPreviewEntrySize, "bytes", "10")
        } else if index == 8 {
            render_arg(res, MessageId::LegacyPreviewEntrySize, "bytes", "5")
        } else {
            copy(res, MessageId::LegacyPreviewEntrySizeNotShown)
        };
        wait_text(
            app,
            &format!("id:legacy-preview-entry-size-{index}"),
            &expected_size,
        )?;
    }
    for (index, name) in [
        "blk", "chr", "dir", "file.txt", "link", "pipe", "sock", "unk", "zfile",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            view_text(app, &format!("id:legacy-preview-entry-name-{index}")),
            *name
        );
    }
    assert_eq!(view_text(app, PREVIEW_ROOT), LEGACY_ROOT_RAW);
    Ok(())
}

#[test]
fn legacy_preview_dynamic_labels_follow_live_locale_without_io() -> Result<(), String> {
    let en = res("en");
    let zh = res("zh-CN");
    let ja = res("ja");
    let es = res("es");
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Blocked {
        gate: gate.clone(),
        reply: Reply::Listing(all_kinds_listing()),
    }]);
    let props = props_with_port(valid_plan(), &probe, &port).with_system_locale_port(Arc::new(
        MutableLocale {
            tag: tag.clone(),
            calls,
        },
    ));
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
    let _release = ReleaseOnDrop(gate.clone());
    app.wait_for("id:bootstrap-root")?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_present(&mut app, PREVIEW_ACTION)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
    wait_id(
        &mut app,
        PREVIEW_RUNNING_MESSAGE,
        &en,
        MessageId::LegacyPreviewRunningMessage,
    )?;
    assert!(!app.screen().matches(PREVIEW_COUNT)?);
    switch_locale(&mut app, &tag, "zh-CN")?;
    wait_id(
        &mut app,
        PREVIEW_RUNNING_MESSAGE,
        &zh,
        MessageId::LegacyPreviewRunningMessage,
    )?;
    wait_id(
        &mut app,
        PREVIEW_RUNNING_NOTE,
        &zh,
        MessageId::StartupRunningNoteRead,
    )?;
    wait_id(&mut app, PREVIEW_CLOSE, &zh, MessageId::Close)?;

    gate.release();
    let counts_all = [1, 2, 1, 1, 1, 1, 1, 1];
    let expected_zh_count = count_text(&zh, 9, false);
    let expected_zh_types = types_text(&zh, counts_all);
    let expected_zh_size = render_arg(&zh, MessageId::LegacyPreviewSize, "bytes", "15");
    wait_text(&mut app, PREVIEW_COUNT, &expected_zh_count)?;
    assert_outcome_locale(
        &mut app,
        &zh,
        &expected_zh_count,
        &expected_zh_types,
        &expected_zh_size,
    )?;
    assert_eq!(port.calls(), 1);
    assert_eq!(probe.calls(), 3);

    for (locale, catalog) in [("ja", &ja), ("es", &es), ("en", &en)] {
        switch_locale(&mut app, &tag, locale)?;
        let expected_count = count_text(catalog, 9, false);
        let expected_types = types_text(catalog, counts_all);
        let expected_size = render_arg(catalog, MessageId::LegacyPreviewSize, "bytes", "15");
        assert_outcome_locale(
            &mut app,
            catalog,
            &expected_count,
            &expected_types,
            &expected_size,
        )?;
        assert_eq!(port.calls(), 1, "{locale}: preview port must not rerun");
        assert_eq!(probe.calls(), 3, "{locale}: check probe must not rerun");
    }
    Ok(())
}

#[test]
fn localized_failure_keeps_error_body_english_and_localizes_controls() -> Result<(), String> {
    let ja = res("ja");
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Failure(
        nekooffice_migration::RootInventoryFailure::PermissionDenied,
    ))]);
    let props = props_with_port(valid_plan(), &probe, &port)
        .with_system_locale_port(Arc::new(FixedLocale("ja")));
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
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_present(&mut app, PREVIEW_ACTION)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    let expected_error = error_text("The legacy folder could not be read: permission denied.");
    wait_text(&mut app, PREVIEW_ERROR, &expected_error)?;
    assert_eq!(view_text(&app, PREVIEW_ERROR), expected_error);
    assert!(!app.screen().matches(PREVIEW_COUNT)?);
    assert!(!app.screen().matches(PREVIEW_TYPES)?);
    assert!(!app.screen().matches(PREVIEW_SIZE)?);
    wait_id(&mut app, PREVIEW_TITLE, &ja, MessageId::LegacyPreviewTitle)?;
    wait_id(&mut app, PREVIEW_CANCEL, &ja, MessageId::DataLocationCancel)?;
    wait_id(&mut app, PREVIEW_RETRY, &ja, MessageId::DataLocationRetry)?;
    wait_id(&mut app, PREVIEW_CLOSE, &ja, MessageId::Close)?;
    Ok(())
}

#[test]
fn localized_result_cancel_clears_dynamic_labels_and_returns_home() -> Result<(), String> {
    let es = res("es");
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port =
        FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(all_kinds_listing()))]);
    let props = props_with_port(valid_plan(), &probe, &port)
        .with_system_locale_port(Arc::new(FixedLocale("es")));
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
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_present(&mut app, PREVIEW_ACTION)?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    let expected_count = count_text(&es, 9, false);
    let expected_types = types_text(&es, [1, 2, 1, 1, 1, 1, 1, 1]);
    let expected_size = render_arg(&es, MessageId::LegacyPreviewSize, "bytes", "15");
    assert_outcome_locale(
        &mut app,
        &es,
        &expected_count,
        &expected_types,
        &expected_size,
    )?;
    app.press(PREVIEW_CANCEL)?;
    app.wait_for("id:page-home")?;
    assert!(!app.screen().matches(PREVIEW_PANEL)?);
    assert!(!app.screen().matches(PREVIEW_COUNT)?);
    assert!(!app.screen().matches(PREVIEW_TYPES)?);
    assert!(!app.screen().matches(PREVIEW_SIZE)?);
    Ok(())
}
