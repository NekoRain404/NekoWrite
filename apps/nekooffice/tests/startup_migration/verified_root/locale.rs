use super::support::*;
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId, ResolvedCatalog};
use nekooffice_platform::VerifiedRootRefusal;
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};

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

fn resolved(locale: &str) -> ResolvedCatalog {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).expect("tag"))
        .expect("resolve")
}

fn copy(res: &ResolvedCatalog, id: MessageId) -> String {
    res.render(&Message::new(id)).expect("message")
}

fn start_verified_with_probe(
    locale_port: Arc<dyn SystemLocalePort>,
    base_path: &str,
    probe_script: Vec<ScriptedCall>,
    port: Arc<FakeVerifiedRootPort>,
    width: f32,
) -> Result<(Headless, Arc<ScriptedProbe>), String> {
    let probe = Arc::new(ScriptedProbe::new(probe_script));
    let props = app_props(plan_for_base(base_path), &probe, port_arc(&port))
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
    Ok((app, probe))
}

fn start_verified(
    locale_port: Arc<dyn SystemLocalePort>,
    base_path: &str,
    probe_script: Vec<ScriptedCall>,
    port: Arc<FakeVerifiedRootPort>,
    width: f32,
) -> Result<Headless, String> {
    start_verified_with_probe(locale_port, base_path, probe_script, port, width).map(|(app, _)| app)
}

fn fixed_start_with_probe(
    locale: &'static str,
    base_path: &str,
    probe_script: Vec<ScriptedCall>,
    port: Arc<FakeVerifiedRootPort>,
    width: f32,
) -> Result<(Headless, Arc<ScriptedProbe>), String> {
    start_verified_with_probe(
        Arc::new(FixedLocale(locale)),
        base_path,
        probe_script,
        port,
        width,
    )
}

fn fixed_start(
    locale: &'static str,
    base_path: &str,
    probe_script: Vec<ScriptedCall>,
    port: Arc<FakeVerifiedRootPort>,
    width: f32,
) -> Result<Headless, String> {
    start_verified(
        Arc::new(FixedLocale(locale)),
        base_path,
        probe_script,
        port,
        width,
    )
}

fn button_text(app: &Headless, selector: &str, expected: &str) {
    assert_eq!(view_text(app, selector), expected, "{selector}");
}

#[path = "locale/confirm.rs"]
mod confirm;

#[test]
fn running_ready_and_invalid_are_localized_in_all_six_locales() -> Result<(), String> {
    for locale in LOCALES {
        let res = resolved(locale);
        let base = fresh_base("locale-running-cancel");
        let base_path = base_string(&base);
        let gate = VerifiedGate::new();
        let _release = VerifiedReleaseOnDrop(gate.clone());
        let port = FakeVerifiedRootPort::new(
            vec![CallStep::Blocked {
                gate: gate.clone(),
                reply: Reply::Real,
            }],
            Vec::new(),
            Vec::new(),
        );
        let mut app = fixed_start(locale, &base_path, all_absent_script(), port, 960.0)?;
        open_panel(&mut app)?;
        wait_present(&mut app, CREATE_ACTION)?;
        app.press(CREATE_ACTION)?;
        wait_present(&mut app, "id:verified-root-confirm")?;
        app.press("id:verified-root-confirm")?;
        wait_text(
            &mut app,
            "id:verified-root-running-title",
            &copy(&res, MessageId::VerifiedRunningTitle),
        )?;
        wait_text(
            &mut app,
            "id:verified-root-running-message",
            &copy(&res, MessageId::VerifiedRunningMessage),
        )?;
        button_text(
            &app,
            "id:verified-root-running-cancel",
            &copy(&res, MessageId::DataLocationCancel),
        );
        button_text(
            &app,
            "id:verified-root-running-close",
            &copy(&res, MessageId::Close),
        );
        assert!(gate.wait_entered(Duration::from_secs(5)));
        app.press("id:verified-root-running-cancel")?;
        wait_text(
            &mut app,
            "id:verified-root-running-message",
            &copy(&res, MessageId::VerifiedRunningCancelRequested),
        )?;
        gate.release();
        wait_text(
            &mut app,
            "id:verified-root-result-kind",
            &copy(&res, MessageId::StartupKindCancelled),
        )?;
        wait_text(&mut app, "id:verified-root-result-message", CANCELLED_TEXT)?;

        let base = fresh_base("locale-ready");
        let base_path = base_string(&base);
        let port = FakeVerifiedRootPort::new(
            vec![CallStep::Immediate(Reply::Real)],
            Vec::new(),
            vec![CheckStep::Immediate(CheckReply::Stale)],
        );
        let mut app = fixed_start(locale, &base_path, all_absent_script(), port, 960.0)?;
        open_panel(&mut app)?;
        wait_present(&mut app, CREATE_ACTION)?;
        app.press(CREATE_ACTION)?;
        wait_present(&mut app, "id:verified-root-confirm")?;
        app.press("id:verified-root-confirm")?;
        wait_text(
            &mut app,
            "id:verified-root-result-kind",
            &copy(&res, MessageId::StartupKindAuthorized),
        )?;
        wait_text(&mut app, "id:verified-root-result-message", READY_TEXT)?;
        wait_present(&mut app, READY_PANEL)?;
        wait_text(
            &mut app,
            READY_STATUS,
            &copy(&res, MessageId::VerifiedReadyStatus),
        )?;
        wait_text(&mut app, RECHECK, &copy(&res, MessageId::VerifiedRecheck))?;
        assert_eq!(
            view_text(&app, READY_TARGET),
            format!("{base_path}/nekooffice")
        );
        button_text(&app, RESULT_CLOSE, &copy(&res, MessageId::Close));
        app.press(RECHECK)?;
        wait_present(&mut app, INVALID_PANEL)?;
        wait_text(
            &mut app,
            INVALID_STATUS,
            &copy(&res, MessageId::VerifiedInvalidStatus),
        )?;
        assert!(!app.screen().matches(READY_PANEL)?);
        assert!(!app.screen().matches(RECHECK)?);
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Flow {
    Create,
    Verify,
}

fn open_verified_outcome(
    locale: &'static str,
    flow: Flow,
    reply: Reply,
) -> Result<(Headless, Arc<FakeVerifiedRootPort>), String> {
    let base = fresh_base("locale-outcome");
    let base_path = base_string(&base);
    let (probe_script, create_script, verify_script, selector) = match flow {
        Flow::Create => (
            all_absent_script(),
            vec![CallStep::Immediate(reply)],
            Vec::new(),
            CREATE_ACTION,
        ),
        Flow::Verify => {
            prepare_existing_root(&base);
            (
                new_only_script(),
                Vec::new(),
                vec![CallStep::Immediate(reply)],
                VERIFY_ACTION,
            )
        }
    };
    let port = FakeVerifiedRootPort::new(create_script, verify_script, Vec::new());
    let mut app = fixed_start(locale, &base_path, probe_script, port.clone(), 960.0)?;
    app.wait_for("id:page-home")?;
    open_panel(&mut app)?;
    wait_present(&mut app, selector)?;
    app.press(selector)?;
    wait_present(&mut app, "id:verified-root-confirm")?;
    app.press("id:verified-root-confirm")?;
    wait_present(&mut app, "id:verified-root-result-kind")?;
    Ok((app, port))
}

#[test]
fn constructible_outcome_kinds_are_localized_in_all_six_locales() -> Result<(), String> {
    let create_cases = [
        (
            Reply::Refused(VerifiedRootRefusal::Unsupported),
            MessageId::StartupKindRefused,
            REFUSED_CREATE_TEXT,
            true,
        ),
        (
            Reply::Refused(VerifiedRootRefusal::Cancelled),
            MessageId::StartupKindCancelled,
            CANCELLED_TEXT,
            true,
        ),
        (
            Reply::MayHaveChanged,
            MessageId::StartupKindMayHaveChanged,
            MAY_HAVE_CHANGED_TEXT,
            true,
        ),
        (
            Reply::Panic,
            MessageId::StartupKindMayHaveChanged,
            WORKER_PANIC_CREATE_TEXT,
            true,
        ),
    ];
    let verify_cases = [
        (
            Reply::Real,
            MessageId::StartupKindAuthorized,
            READY_TEXT,
            false,
        ),
        (
            Reply::Refused(VerifiedRootRefusal::Unsupported),
            MessageId::StartupKindRefused,
            REFUSED_VERIFY_TEXT,
            true,
        ),
        (
            Reply::Refused(VerifiedRootRefusal::Cancelled),
            MessageId::StartupKindCancelled,
            CANCELLED_TEXT,
            true,
        ),
        (
            Reply::Indeterminate,
            MessageId::StartupKindIndeterminate,
            INDETERMINATE_TEXT,
            true,
        ),
        (
            Reply::Panic,
            MessageId::StartupKindIndeterminate,
            INDETERMINATE_TEXT,
            true,
        ),
    ];
    for locale in LOCALES {
        let res = resolved(locale);
        for (reply, kind, message, can_retry) in create_cases {
            let (mut app, port) = open_verified_outcome(locale, Flow::Create, reply)?;
            wait_text(&mut app, "id:verified-root-result-kind", &copy(&res, kind))?;
            wait_text(&mut app, "id:verified-root-result-message", message)?;
            if can_retry {
                button_text(
                    &app,
                    "id:verified-root-retry",
                    &copy(&res, MessageId::DataLocationRetry),
                );
            } else {
                assert!(!app.screen().matches("id:verified-root-retry")?);
            }
            button_text(
                &app,
                "id:verified-root-close",
                &copy(&res, MessageId::Close),
            );
            assert_eq!(port.creates().len(), 1);
            assert_eq!(port.verifies().len(), 0);
        }
        for (reply, kind, message, can_retry) in verify_cases {
            let (mut app, port) = open_verified_outcome(locale, Flow::Verify, reply)?;
            wait_text(&mut app, "id:verified-root-result-kind", &copy(&res, kind))?;
            wait_text(&mut app, "id:verified-root-result-message", message)?;
            if can_retry {
                button_text(
                    &app,
                    "id:verified-root-retry",
                    &copy(&res, MessageId::DataLocationRetry),
                );
            } else {
                assert!(!app.screen().matches("id:verified-root-retry")?);
            }
            button_text(
                &app,
                "id:verified-root-close",
                &copy(&res, MessageId::Close),
            );
            assert_eq!(port.creates().len(), 0);
            assert_eq!(port.verifies().len(), 1);
        }
    }
    Ok(())
}

fn switch_to(tag: &Arc<Mutex<String>>, app: &mut Headless, locale: &str) -> Result<(), String> {
    *tag.lock().expect("tag") = locale.to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    Ok(())
}

fn assert_fit(app: &Headless, panel: &str, buttons: &[&str], width: f32) -> Result<(), String> {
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
        assert!(b.origin.x.0 + b.size.width.0 <= width, "{selector}: {b:?}");
        assert!(b.origin.y.0 + b.size.height.0 <= 640.0, "{selector}: {b:?}");
        Ok(())
    };
    check(panel)?;
    let mut previous: Option<(f32, f32)> = None;
    for selector in buttons {
        check(selector)?;
        let origin = app
            .screen()
            .layout(selector)?
            .expect("layout")
            .bounds
            .origin;
        let now = (origin.x.0, origin.y.0);
        if let Some(prev) = previous {
            let same_row = (prev.1 - now.1).abs() < 0.5;
            assert!(
                if same_row {
                    now.0 > prev.0
                } else {
                    now.1 > prev.1
                },
                "{selector} out of order"
            );
        }
        previous = Some(now);
    }
    Ok(())
}

fn assert_horizontal_fit(app: &Headless, selectors: &[&str], width: f32) -> Result<(), String> {
    for selector in selectors {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing {selector}"))?;
        let b = layout.bounds;
        assert!(
            b.origin.x.0 >= 0.0 && b.origin.x.0 + b.size.width.0 <= width,
            "{selector}: {b:?}"
        );
    }
    Ok(())
}

#[test]
fn es_ja_420px_verified_flow_long_copy_and_buttons_fit() -> Result<(), String> {
    for locale in ["ja", "es"] {
        let res = resolved(locale);
        let base = fresh_base(&format!("locale-layout-{}", "long-segment-".repeat(8)));
        let base_path = base_string(&base);
        let gate = VerifiedGate::new();
        let _release = VerifiedReleaseOnDrop(gate.clone());
        let port = FakeVerifiedRootPort::new(
            vec![CallStep::Blocked {
                gate: gate.clone(),
                reply: Reply::Panic,
            }],
            Vec::new(),
            Vec::new(),
        );
        let mut app = fixed_start(locale, &base_path, all_absent_script(), port, 420.0)?;
        open_panel(&mut app)?;
        wait_present(&mut app, CREATE_ACTION)?;
        app.press(CREATE_ACTION)?;
        wait_present(&mut app, "id:verified-root-confirm-title")?;
        assert_fit(
            &app,
            "id:verified-root-confirm-panel",
            &[
                "id:verified-root-confirm",
                "id:verified-root-confirm-cancel",
            ],
            420.0,
        )?;
        assert_horizontal_fit(
            &app,
            &[
                "id:verified-root-confirm-title",
                "id:verified-root-confirm-target",
                "id:verified-root-confirm-impact",
            ],
            420.0,
        )?;
        app.press("id:verified-root-confirm")?;
        wait_present(&mut app, "id:verified-root-running-title")?;
        assert!(gate.wait_entered(Duration::from_secs(5)));
        assert_fit(
            &app,
            "id:verified-root-running-panel",
            &[
                "id:verified-root-running-cancel",
                "id:verified-root-running-close",
            ],
            420.0,
        )?;
        assert_horizontal_fit(
            &app,
            &[
                "id:verified-root-running-title",
                "id:verified-root-running-message",
            ],
            420.0,
        )?;
        gate.release();
        wait_text(
            &mut app,
            "id:verified-root-result-kind",
            &copy(&res, MessageId::StartupKindMayHaveChanged),
        )?;
        wait_text(
            &mut app,
            "id:verified-root-result-message",
            WORKER_PANIC_CREATE_TEXT,
        )?;
        assert_fit(
            &app,
            "id:verified-root-result-panel",
            &["id:verified-root-retry", "id:verified-root-close"],
            420.0,
        )?;
        assert_horizontal_fit(
            &app,
            &[
                "id:verified-root-result-kind",
                "id:verified-root-result-message",
            ],
            420.0,
        )?;

        let base = fresh_base(&format!(
            "locale-layout-ready-{}",
            "long-segment-".repeat(8)
        ));
        let base_path = base_string(&base);
        let port = FakeVerifiedRootPort::new(
            vec![CallStep::Immediate(Reply::Real)],
            Vec::new(),
            vec![CheckStep::Immediate(CheckReply::Stale)],
        );
        let mut app = fixed_start(locale, &base_path, all_absent_script(), port, 420.0)?;
        open_panel(&mut app)?;
        wait_present(&mut app, CREATE_ACTION)?;
        app.press(CREATE_ACTION)?;
        wait_present(&mut app, "id:verified-root-confirm")?;
        app.press("id:verified-root-confirm")?;
        wait_present(&mut app, "id:verified-root-result-kind")?;
        wait_text(
            &mut app,
            "id:verified-root-result-kind",
            &copy(&res, MessageId::StartupKindAuthorized),
        )?;
        wait_present(&mut app, READY_PANEL)?;
        assert_fit(
            &app,
            "id:verified-root-result-panel",
            &["id:verified-root-close"],
            420.0,
        )?;
        assert_fit(&app, READY_PANEL, &[RECHECK], 420.0)?;
        assert_horizontal_fit(&app, &[READY_STATUS, READY_TARGET], 420.0)?;
        app.press(RECHECK)?;
        wait_present(&mut app, INVALID_PANEL)?;
        assert_fit(&app, INVALID_PANEL, &[], 420.0)?;
        assert_horizontal_fit(&app, &[INVALID_STATUS], 420.0)?;
    }
    Ok(())
}
