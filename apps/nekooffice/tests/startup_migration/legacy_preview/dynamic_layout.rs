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

fn render_arg(res: &ResolvedCatalog, id: MessageId, name: &'static str, value: &str) -> String {
    res.render(&Message::with_text(id, name, value))
        .expect("message")
}

fn count_text(res: &ResolvedCatalog, count: usize, truncated: bool) -> String {
    render_arg(
        res,
        if truncated {
            MessageId::LegacyPreviewCountTruncated
        } else {
            MessageId::LegacyPreviewCount
        },
        "count",
        &count.to_string(),
    )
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

fn longest_listing() -> nekooffice_migration::RootInventoryListing {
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
            regular(b"file.txt", u64::MAX),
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
        ],
        Some(nekooffice_migration::RootInventoryTruncation::EntryNameTooLong),
    )
}

fn assert_horizontal_fit(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("missing layout for {selector}"))?;
    assert!(!layout.hidden, "{selector} must not be hidden");
    let bounds = layout.bounds;
    assert!(bounds.origin.x.0 >= 0.0, "{selector}: {bounds:?}");
    assert!(
        bounds.origin.x.0 + bounds.size.width.0 <= width,
        "{selector} overflows width {width}: {bounds:?}"
    );
    Ok(())
}

fn assert_footer(app: &Headless, width: f32) -> Result<(), String> {
    let mut previous: Option<(f32, f32)> = None;
    for selector in [PREVIEW_RETRY, PREVIEW_CANCEL, PREVIEW_CLOSE] {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing {selector}"))?;
        assert!(!layout.hidden && !layout.clipped, "{selector}");
        let bounds = layout.bounds;
        assert!(bounds.origin.x.0 >= 0.0 && bounds.origin.y.0 >= 0.0);
        assert!(bounds.origin.x.0 + bounds.size.width.0 <= width);
        assert!(bounds.origin.y.0 + bounds.size.height.0 <= 640.0);
        let origin = (bounds.origin.x.0, bounds.origin.y.0);
        if let Some(prev) = previous {
            assert!(
                if (prev.1 - origin.1).abs() < 0.5 {
                    origin.0 > prev.0
                } else {
                    origin.1 > prev.1
                },
                "{selector} out of order"
            );
        }
        previous = Some(origin);
    }
    Ok(())
}

#[test]
fn longest_es_ja_dynamic_copy_stays_within_420_and_960_widths() -> Result<(), String> {
    for locale in ["es", "ja"] {
        let res = res(locale);
        for width in [420.0, 960.0] {
            let probe = Arc::new(ScriptedProbe::new(legacy_script()));
            let port = FakeRootInventoryPort::new(vec![Step::Immediate(Reply::Listing(
                longest_listing(),
            ))]);
            let props = props_with_port(valid_plan(), &probe, &port)
                .with_system_locale_port(Arc::new(FixedLocale(locale)));
            let config = EngineConfig {
                viewport: Size::new(Points(width), Points(640.0)),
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
            let expected_count = count_text(&res, 8, true);
            let expected_types = types_text(&res, [1, 1, 1, 1, 1, 1, 1, 1]);
            let expected_size = render_arg(
                &res,
                MessageId::LegacyPreviewSizePartial,
                "bytes",
                &u64::MAX.to_string(),
            );
            wait_text(&mut app, PREVIEW_COUNT, &expected_count)?;
            wait_text(&mut app, PREVIEW_TYPES, &expected_types)?;
            wait_text(&mut app, PREVIEW_SIZE, &expected_size)?;
            wait_text(
                &mut app,
                "id:legacy-preview-entry-size-3",
                &render_arg(
                    &res,
                    MessageId::LegacyPreviewEntrySize,
                    "bytes",
                    &u64::MAX.to_string(),
                ),
            )?;
            for selector in [
                PREVIEW_PANEL,
                PREVIEW_COUNT,
                PREVIEW_TYPES,
                PREVIEW_SIZE,
                PREVIEW_ENTRIES,
            ] {
                assert_horizontal_fit(&app, selector, width)?;
            }
            for index in 0..8 {
                assert_horizontal_fit(
                    &app,
                    &format!("id:legacy-preview-entry-type-{index}"),
                    width,
                )?;
                assert_horizontal_fit(
                    &app,
                    &format!("id:legacy-preview-entry-size-{index}"),
                    width,
                )?;
            }
            assert_footer(&app, width)?;
        }
    }
    Ok(())
}
