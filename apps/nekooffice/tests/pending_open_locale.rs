//! Six-language localization slice for the Home pending-open panel.

#![cfg(target_os = "linux")]

use std::ffi::OsString;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_app::startup_migration::pending_open::{PendingOpenSnapshot, parse_invocation};
use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId, ResolvedCatalog};
use nekooffice_migration::{
    CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupEnvironment, StartupPlan,
    plan_from_environment,
};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];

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

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

fn valid_plan() -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from("/tmp/nko129-pending-locale")),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    plan
}

fn parse(values: &[&str]) -> PendingOpenSnapshot {
    let owned: Vec<OsString> = values.iter().map(OsString::from).collect();
    parse_invocation(&owned, None)
}

fn parse_os(values: &[OsString]) -> PendingOpenSnapshot {
    parse_invocation(values, None)
}

fn resolved(locale: &str) -> ResolvedCatalog {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).expect("tag"))
        .expect("resolve")
}

fn copy(res: &ResolvedCatalog, id: MessageId) -> String {
    res.render(&Message::new(id)).expect("message")
}

fn copy_arg(res: &ResolvedCatalog, id: MessageId, name: &'static str, value: &str) -> String {
    res.render(&Message::with_text(id, name, value))
        .expect("message")
}

fn start_locale(
    snapshot: PendingOpenSnapshot,
    locale_port: Arc<dyn SystemLocalePort>,
    width: f32,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::with_pending_open(valid_plan(), probe, snapshot)
        .with_system_locale_port(locale_port);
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
    Ok(app)
}

fn start_fixed(
    locale: &'static str,
    snapshot: PendingOpenSnapshot,
    width: f32,
) -> Result<Headless, String> {
    start_locale(snapshot, Arc::new(FixedLocale(locale)), width)
}

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, selector) == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} == {expected:?}; got {:?}",
                view_text(app, selector)
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_gone(app: &mut Headless, selector: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if !app.screen().matches(selector)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {selector} to disappear"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_present(app: &mut Headless, selector: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if app.screen().matches(selector)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {selector}"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

#[test]
fn pending_panel_copy_is_exact_in_six_locales() -> Result<(), String> {
    for locale in LOCALES {
        let res = resolved(locale);
        let snapshot = parse(&["/tmp/one.md", "/tmp/two.md"]);
        let mut app = start_fixed(locale, snapshot, 960.0)?;
        wait_present(&mut app, "id:pending-open-panel")?;
        wait_text(
            &mut app,
            "id:pending-open-count",
            &copy_arg(&res, MessageId::StartupPendingCount, "count", "2"),
        )?;
        wait_text(
            &mut app,
            "id:pending-open-first-id",
            &copy_arg(&res, MessageId::StartupPendingFirstId, "id", "1"),
        )?;
        assert_eq!(view_text(&app, "id:pending-open-first-path"), "/tmp/one.md");
        for (selector, id) in [
            (
                "id:pending-open-not-opened",
                MessageId::StartupPendingNotOpened,
            ),
            (
                "id:pending-open-root-unverified",
                MessageId::StartupPendingRootUnverified,
            ),
            ("id:pending-open-not-kept", MessageId::StartupPendingNotKept),
        ] {
            wait_text(&mut app, selector, &copy(&res, id))?;
        }
        assert_eq!(
            view_text(&app, "id:pending-open-cancel-first"),
            copy(&res, MessageId::StartupPendingCancelFirst)
        );
        assert!(!app.screen().matches("id:pending-open-rejected-count")?);
        assert!(!app.screen().matches("id:pending-open-rejection")?);

        let batch = parse(&["/tmp/valid.md", "--new-window", "-x", "file:///a", "", "-z"]);
        let rejections: Vec<(usize, &'static str)> = batch
            .rejections()
            .iter()
            .map(|rejection| (rejection.position(), rejection.kind().message()))
            .collect();
        let mut app = start_fixed(locale, batch, 960.0)?;
        wait_text(
            &mut app,
            "id:pending-open-count",
            &copy_arg(&res, MessageId::StartupPendingCount, "count", "0"),
        )?;
        wait_text(
            &mut app,
            "id:pending-open-rejected-count",
            &copy_arg(&res, MessageId::StartupPendingRejectedCount, "count", "5"),
        )?;
        let lines = app.screen().texts();
        for (position, message) in rejections {
            let expected = format!("Argument {position}: {message}");
            assert!(
                lines.contains(&expected.as_str()),
                "{locale}: missing English rejection {expected:?}"
            );
        }
        assert!(!app.screen().matches("id:pending-open-first-id")?);
        assert!(!app.screen().matches("id:pending-open-cancel-first")?);
    }
    Ok(())
}

#[test]
fn pending_live_switch_updates_copy_without_changing_queue_or_cancel_callback() -> Result<(), String>
{
    let en = resolved("en");
    let ja = resolved("ja");
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let port = Arc::new(MutableLocale {
        tag: Arc::clone(&tag),
        calls: Arc::clone(&calls),
    });
    let snapshot = parse(&["/tmp/one.md", "/tmp/two.md"]);
    let mut app = start_locale(snapshot, port, 960.0)?;
    wait_text(
        &mut app,
        "id:pending-open-count",
        &copy_arg(&en, MessageId::StartupPendingCount, "count", "2"),
    )?;
    assert_eq!(view_text(&app, "id:pending-open-first-path"), "/tmp/one.md");
    *tag.lock().expect("tag") = "ja".to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    wait_text(
        &mut app,
        "id:pending-open-count",
        &copy_arg(&ja, MessageId::StartupPendingCount, "count", "2"),
    )?;
    wait_text(
        &mut app,
        "id:pending-open-not-kept",
        &copy(&ja, MessageId::StartupPendingNotKept),
    )?;
    assert_eq!(
        view_text(&app, "id:pending-open-first-id"),
        copy_arg(&ja, MessageId::StartupPendingFirstId, "id", "1")
    );
    assert_eq!(view_text(&app, "id:pending-open-first-path"), "/tmp/one.md");
    assert!(calls.load(Ordering::SeqCst) >= 2);
    app.press("id:pending-open-cancel-first")?;
    wait_text(
        &mut app,
        "id:pending-open-count",
        &copy_arg(&ja, MessageId::StartupPendingCount, "count", "1"),
    )?;
    wait_text(
        &mut app,
        "id:pending-open-first-id",
        &copy_arg(&ja, MessageId::StartupPendingFirstId, "id", "2"),
    )?;
    assert_eq!(view_text(&app, "id:pending-open-first-path"), "/tmp/two.md");
    app.press("id:pending-open-cancel-first")?;
    wait_gone(&mut app, "id:pending-open-panel")?;
    assert!(!app.screen().matches("id:pending-open-panel")?);
    assert!(!app.screen().matches("id:pending-open-cancel-first")?);
    Ok(())
}

#[test]
fn es_ja_420px_long_pending_copy_stays_reachable() -> Result<(), String> {
    let mut args = vec![OsString::from(format!(
        "/tmp/{}/草稿.md",
        "very-long-directory-segment-".repeat(8)
    ))];
    for index in 1..1234 {
        args.push(OsString::from(format!("/tmp/file-{index}.md")));
    }
    for locale in ["ja", "es"] {
        let snapshot = parse_os(&args);
        let mut app = start_fixed(locale, snapshot, 420.0)?;
        wait_present(&mut app, "id:pending-open-panel")?;
        let panel = app
            .screen()
            .layout("id:pending-open-panel")?
            .expect("pending panel layout");
        assert!(!panel.hidden && !panel.clipped, "{locale}");
        let bounds = panel.bounds;
        assert!(bounds.origin.x.0 >= 0.0 && bounds.origin.y.0 >= 0.0);
        assert!(bounds.origin.x.0 + bounds.size.width.0 <= 420.0);
        assert!(bounds.origin.y.0 + bounds.size.height.0 <= 640.0);
        for selector in [
            "id:pending-open-count",
            "id:pending-open-first-id",
            "id:pending-open-first-path",
            "id:pending-open-not-opened",
            "id:pending-open-root-unverified",
            "id:pending-open-not-kept",
        ] {
            let layout = app
                .screen()
                .layout(selector)?
                .ok_or_else(|| format!("missing {selector}"))?;
            let b = layout.bounds;
            assert!(
                b.origin.x.0 >= 0.0 && b.origin.x.0 + b.size.width.0 <= 420.0,
                "{selector}: {b:?}"
            );
        }
        let cancel = app
            .screen()
            .layout("id:pending-open-cancel-first")?
            .expect("cancel layout");
        assert!(!cancel.hidden && !cancel.clipped);
        let b = cancel.bounds;
        assert!(
            b.origin.x.0 >= 0.0 && b.origin.x.0 + b.size.width.0 <= 420.0,
            "{b:?}"
        );
        assert!(
            b.origin.y.0 >= 0.0 && b.origin.y.0 + b.size.height.0 <= 640.0,
            "{b:?}"
        );
        app.press("id:pending-open-cancel-first")?;
        wait_text(
            &mut app,
            "id:pending-open-count",
            &copy_arg(
                &resolved(locale),
                MessageId::StartupPendingCount,
                "count",
                "1233",
            ),
        )?;
        assert_eq!(
            view_text(&app, "id:pending-open-first-id"),
            copy_arg(
                &resolved(locale),
                MessageId::StartupPendingFirstId,
                "id",
                "2"
            )
        );
    }
    Ok(())
}
