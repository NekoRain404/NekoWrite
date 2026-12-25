use super::support::*;
use super::wait_present;
use super::*;
use std::sync::Arc;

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

fn start_locale(props: AppProps, locale: &'static str) -> Result<Headless, String> {
    let props = props.with_system_locale_port(Arc::new(FixedLocale(locale)));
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

#[test]
fn legacy_preview_fixed_copy_is_localized_in_six_locales() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let res = res(locale);
        let gate = CallGate::new();
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeRootInventoryPort::new(vec![Step::Blocked {
            gate: gate.clone(),
            reply: Reply::Listing(listing(vec![regular(b"note.txt", 22)], None)),
        }]);
        let mut app = start_locale(props_with_port(valid_plan(), &probe, &port), locale)?;
        let _release = ReleaseOnDrop(gate.clone());
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            PREVIEW_ACTION,
            &copy(&res, MessageId::DataLocationPreviewLegacy),
        )?;
        app.press(PREVIEW_ACTION)?;
        wait_present(&mut app, PREVIEW_PANEL)?;
        assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
        for (selector, id) in [
            (PREVIEW_TITLE, MessageId::LegacyPreviewTitle),
            (PREVIEW_NOTE, MessageId::LegacyPreviewNote),
            (PREVIEW_ROOT_LABEL, MessageId::StartupLegacyFolderUnverified),
            (PREVIEW_BOUNDARY, MessageId::LegacyPreviewBoundary),
            (
                PREVIEW_RUNNING_MESSAGE,
                MessageId::LegacyPreviewRunningMessage,
            ),
            (PREVIEW_RUNNING_NOTE, MessageId::StartupRunningNoteRead),
            (PREVIEW_CLOSE, MessageId::Close),
        ] {
            wait_text(&mut app, selector, &copy(&res, id))?;
        }
        assert_eq!(view_text(&app, PREVIEW_ROOT), LEGACY_ROOT_RAW);
        gate.release();
        let expected_count = count_text(&res, 1, false);
        wait_until(
            &mut app,
            |app| view_text(app, PREVIEW_COUNT) == expected_count,
            "summary result",
        )?;
        wait_text(
            &mut app,
            PREVIEW_CANCEL,
            &copy(&res, MessageId::DataLocationCancel),
        )?;
        wait_text(
            &mut app,
            PREVIEW_RETRY,
            &copy(&res, MessageId::DataLocationRetry),
        )?;
        wait_text(&mut app, PREVIEW_CLOSE, &copy(&res, MessageId::Close))?;
    }
    Ok(())
}

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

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

fn wait_id(
    app: &mut Headless,
    selector: &str,
    res: &ResolvedCatalog,
    id: MessageId,
) -> Result<(), String> {
    wait_text(app, selector, &copy(res, id))
}

#[test]
fn legacy_live_switch_updates_running_and_outcome_copy() -> Result<(), String> {
    let en = res("en");
    let ja = res("ja");
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(legacy_script()));
    let port = FakeRootInventoryPort::new(vec![Step::Blocked {
        gate: gate.clone(),
        reply: Reply::Listing(listing(vec![regular(b"note.txt", 22)], None)),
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
    wait_id(
        &mut app,
        PREVIEW_ACTION,
        &en,
        MessageId::DataLocationPreviewLegacy,
    )?;
    app.press(PREVIEW_ACTION)?;
    wait_present(&mut app, PREVIEW_PANEL)?;
    assert!(gate.wait_entered(std::time::Duration::from_secs(5)));
    *tag.lock().expect("tag") = "ja".to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    wait_id(&mut app, PREVIEW_TITLE, &ja, MessageId::LegacyPreviewTitle)?;
    wait_id(
        &mut app,
        PREVIEW_RUNNING_MESSAGE,
        &ja,
        MessageId::LegacyPreviewRunningMessage,
    )?;
    wait_id(
        &mut app,
        PREVIEW_RUNNING_NOTE,
        &ja,
        MessageId::StartupRunningNoteRead,
    )?;
    wait_id(&mut app, PREVIEW_CLOSE, &ja, MessageId::Close)?;
    gate.release();
    let expected_count = count_text(&ja, 1, false);
    wait_until(
        &mut app,
        |app| view_text(app, PREVIEW_COUNT) == expected_count,
        "summary result",
    )?;
    wait_id(&mut app, PREVIEW_CANCEL, &ja, MessageId::DataLocationCancel)?;
    wait_id(&mut app, PREVIEW_RETRY, &ja, MessageId::DataLocationRetry)?;
    Ok(())
}

fn assert_fit(app: &Headless, panel: &str, buttons: &[&str]) -> Result<(), String> {
    let check = |selector: &str| -> Result<(), String> {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing {selector}"))?;
        assert!(!layout.hidden && !layout.clipped, "{selector}");
        let b = layout.bounds;
        assert!(
            b.origin.x.0 >= 0.0 && b.origin.y.0 >= 0.0,
            "{selector}: {b:?}"
        );
        assert!(b.origin.x.0 + b.size.width.0 <= 420.0, "{selector}: {b:?}");
        assert!(b.origin.y.0 + b.size.height.0 <= 640.0, "{selector}: {b:?}");
        Ok(())
    };
    check(panel)?;
    let mut prev: Option<(f32, f32)> = None;
    for selector in buttons {
        check(selector)?;
        let origin = app
            .screen()
            .layout(selector)?
            .expect("layout")
            .bounds
            .origin;
        let now = (origin.x.0, origin.y.0);
        if let Some(p) = prev {
            assert!(
                if (p.1 - now.1).abs() < 0.5 {
                    now.0 > p.0
                } else {
                    now.1 > p.1
                },
                "{selector} out of order"
            );
        }
        prev = Some(now);
    }
    Ok(())
}

#[test]
fn es_ja_420px_legacy_running_and_outcome_stay_reachable() -> Result<(), String> {
    for locale in ["ja", "es"] {
        let res = res(locale);
        let gate = CallGate::new();
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeRootInventoryPort::new(vec![Step::Blocked {
            gate: gate.clone(),
            reply: Reply::Listing(listing(vec![regular(b"note.txt", 22)], None)),
        }]);
        let props = props_with_port(valid_plan(), &probe, &port)
            .with_system_locale_port(Arc::new(FixedLocale(locale)));
        let config = EngineConfig {
            viewport: Size::new(Points(420.0), Points(640.0)),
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
        assert_fit(&app, PREVIEW_PANEL, &[PREVIEW_CLOSE])?;
        wait_id(
            &mut app,
            PREVIEW_BOUNDARY,
            &res,
            MessageId::LegacyPreviewBoundary,
        )?;
        gate.release();
        let expected_count = count_text(&res, 1, false);
        wait_until(
            &mut app,
            |app| view_text(app, PREVIEW_COUNT) == expected_count,
            "summary result",
        )?;
        assert_fit(&app, PREVIEW_PANEL, &[PREVIEW_CANCEL, PREVIEW_CLOSE])?;
        wait_id(
            &mut app,
            PREVIEW_CANCEL,
            &res,
            MessageId::DataLocationCancel,
        )?;
        wait_id(&mut app, PREVIEW_CLOSE, &res, MessageId::Close)?;
    }
    Ok(())
}

#[test]
fn empty_truncated_symlink_and_special_branches_localize_in_six_locales() -> Result<(), String> {
    use nekooffice_migration::RootInventoryEntryKind;
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let res = res(locale);
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
            Vec::new(),
            None,
        )))]);
        let mut app = start_locale(props_with_port(valid_plan(), &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, PREVIEW_ACTION)?;
        app.press(PREVIEW_ACTION)?;
        wait_present(&mut app, PREVIEW_PANEL)?;
        wait_id(&mut app, PREVIEW_EMPTY, &res, MessageId::LegacyPreviewEmpty)?;
        assert!(!app.screen().matches(PREVIEW_TRUNCATED)?);
        assert_eq!(view_text(&app, PREVIEW_COUNT), count_text(&res, 0, false));
        assert_eq!(view_text(&app, PREVIEW_TYPES), types_text(&res, [0; 8]));
        assert_eq!(
            view_text(&app, PREVIEW_SIZE),
            render_arg(&res, MessageId::LegacyPreviewSize, "bytes", "0")
        );

        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
            vec![regular(b"a", 7)],
            Some(nekooffice_migration::RootInventoryTruncation::EntryNameTooLong),
        )))]);
        let mut app = start_locale(props_with_port(valid_plan(), &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, PREVIEW_ACTION)?;
        app.press(PREVIEW_ACTION)?;
        wait_present(&mut app, PREVIEW_PANEL)?;
        wait_id(
            &mut app,
            PREVIEW_TRUNCATED,
            &res,
            MessageId::LegacyPreviewTruncated,
        )?;
        assert_eq!(view_text(&app, PREVIEW_COUNT), count_text(&res, 1, true));
        assert_eq!(
            view_text(&app, PREVIEW_SIZE),
            render_arg(&res, MessageId::LegacyPreviewSizePartial, "bytes", "7")
        );

        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
            vec![
                special(b"link", RootInventoryEntryKind::Symlink),
                special(b"pipe", RootInventoryEntryKind::Fifo),
            ],
            None,
        )))]);
        let mut app = start_locale(props_with_port(valid_plan(), &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, PREVIEW_ACTION)?;
        app.press(PREVIEW_ACTION)?;
        wait_present(&mut app, PREVIEW_PANEL)?;
        wait_id(
            &mut app,
            PREVIEW_SYMLINK_NOTE,
            &res,
            MessageId::LegacyPreviewSymlinkNote,
        )?;
        wait_id(
            &mut app,
            PREVIEW_SPECIAL_NOTE,
            &res,
            MessageId::LegacyPreviewSpecialNote,
        )?;
        assert!(
            app.screen()
                .texts()
                .contains(&copy(&res, MessageId::LegacyPreviewEntryKindSymlink).as_str())
        );
        assert!(
            app.screen()
                .texts()
                .contains(&copy(&res, MessageId::LegacyPreviewEntryKindFifo).as_str())
        );
    }
    Ok(())
}

#[test]
fn size_overflow_and_normal_size_both_localize_in_six_locales() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let res = res(locale);
        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
            vec![regular(b"a", u64::MAX), regular(b"b", 1)],
            None,
        )))]);
        let mut app = start_locale(props_with_port(valid_plan(), &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, PREVIEW_ACTION)?;
        app.press(PREVIEW_ACTION)?;
        wait_present(&mut app, PREVIEW_PANEL)?;
        wait_id(
            &mut app,
            PREVIEW_SIZE,
            &res,
            MessageId::LegacyPreviewSizeOverflow,
        )?;
        assert_eq!(view_text(&app, PREVIEW_COUNT), count_text(&res, 2, false));
        assert_eq!(
            view_text(&app, "id:legacy-preview-entry-size-0"),
            render_arg(
                &res,
                MessageId::LegacyPreviewEntrySize,
                "bytes",
                &u64::MAX.to_string(),
            )
        );

        let probe = Arc::new(ScriptedProbe::new(legacy_script()));
        let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(listing(
            vec![regular(b"a", 7)],
            None,
        )))]);
        let mut app = start_locale(props_with_port(valid_plan(), &probe, &port), locale)?;
        app.wait_for("id:page-home")?;
        open_panel(&mut app)?;
        wait_present(&mut app, PREVIEW_ACTION)?;
        app.press(PREVIEW_ACTION)?;
        wait_present(&mut app, PREVIEW_PANEL)?;
        wait_text(
            &mut app,
            PREVIEW_SIZE,
            &render_arg(&res, MessageId::LegacyPreviewSize, "bytes", "7"),
        )?;
        wait_text(
            &mut app,
            "id:legacy-preview-entry-size-0",
            &render_arg(&res, MessageId::LegacyPreviewEntrySize, "bytes", "7"),
        )?;
    }
    Ok(())
}
