//! Locale adoption from settings and stale-receipt/root-error behavior.

#![cfg(target_os = "linux")]
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::LinuxVerifiedRootPort;
use nekooffice_platform::settings::{ColorSchemeChoice, SettingsDocument, SettingsFileRefusal};
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "settings_persist/fake.rs"]
mod fake;
#[path = "settings_persist/support.rs"]
mod support;
use fake::{FakeSettingsPort, Gate, ReadReply, ReadStep, ReleaseOnDrop, WriteReply, WriteStep};
use support::*;

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn wait_text_contains(app: &mut Headless, selector: &str, needle: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, selector).contains(needle) {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} to contain {needle:?}; got {:?}",
                view_text(app, selector)
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

#[derive(Clone)]
struct ScriptedPort(Arc<Mutex<VecDeque<SystemLocaleRead>>>);

impl ScriptedPort {
    fn new(steps: Vec<SystemLocaleRead>) -> Self {
        Self(Arc::new(Mutex::new(steps.into())))
    }
}

impl SystemLocalePort for ScriptedPort {
    fn read(
        &self,
        _cancel: &nekooffice_platform::settings::SettingsCancelFlag,
    ) -> SystemLocaleRead {
        self.0
            .lock()
            .expect("reads")
            .pop_front()
            .unwrap_or(SystemLocaleRead::Unavailable)
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

fn candidate(tag: &str) -> SystemLocaleRead {
    SystemLocaleRead::Candidates(vec![
        nekooffice_localization::LanguageTag::parse(tag).expect("tag"),
    ])
}

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

fn start_headless(props: AppProps) -> Result<Headless, String> {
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

fn start_locale_app(
    tag: &str,
    port: ScriptedPort,
    reads: Vec<ReadStep>,
    writes: Vec<WriteStep>,
) -> Result<(Headless, FakeSettingsPort, fake::FakeLease), String> {
    let base = fresh_base(tag);
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let fake = FakeSettingsPort::new(reads, writes);
    let lease = fake.install(seed + 1);
    let props = AppProps::new(plan_for_base(&base_string(&base)), Arc::new(FsProbe))
        .with_verified_root_port(Arc::new(LinuxVerifiedRootPort::new()))
        .with_verified_root_seeds(0, seed)
        .with_system_locale_port(Arc::new(port));
    let mut app = start_headless(props)?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    Ok((app, fake, lease))
}

fn decode_write(fake: &FakeSettingsPort, index: usize) -> SettingsDocument {
    SettingsDocument::decode(fake.writes()[index].request.bytes.as_bytes())
        .expect("written settings")
}

fn padded_document(total: usize) -> Vec<u8> {
    let prefix = br#"{"schema":1,"colorScheme":"system","x":""#;
    let suffix = br#""}"#;
    let pad = total
        .checked_sub(prefix.len() + suffix.len())
        .expect("padded settings has room");
    let mut bytes = prefix.to_vec();
    bytes.extend(std::iter::repeat_n(b'a', pad));
    bytes.extend_from_slice(suffix);
    assert_eq!(bytes.len(), total);
    bytes
}

#[test]
fn persisted_locale_is_adopted_before_panel_selection() -> Result<(), String> {
    let bytes = SettingsDocument::default()
        .with_locale_tag("ja")
        .expect("tag")
        .encode()
        .unwrap()
        .into_bytes();
    let port = ScriptedPort::new(vec![candidate("en")]);
    let (mut app, _fake, _lease) = start_locale_app(
        "locale-adopt-persisted",
        port,
        vec![ReadStep::immediate(ReadReply::Present {
            bytes,
            baseline: fake::baseline(1),
        })],
        Vec::new(),
    )?;
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-ja"))?
            .expect("ja radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-system"))?
            .expect("system radio")
            .checked,
        Some(nsh_core::Checked::False)
    );
    Ok(())
}

#[test]
fn stale_save_receipt_does_not_rollback_runtime_and_latest_wins() -> Result<(), String> {
    let gate = Gate::new();
    let _release = ReleaseOnDrop(gate.clone());
    let port = ScriptedPort::new(vec![candidate("en")]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-stale-save",
        port,
        vec![ReadStep::immediate(ReadReply::Absent)],
        vec![
            WriteStep {
                gate: Some(gate.clone()),
                reply: WriteReply::Replaced(fake::baseline(2)),
            },
            WriteStep::immediate(WriteReply::Replaced(fake::baseline(3))),
        ],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-ja")?;
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
    assert!(gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-language-es")?;
    wait_text_contains(&mut app, "id:settings-title", "Configuración")?;
    gate.release();
    assert!(fake.wait_writes(2, Duration::from_secs(5)));
    wait_text_contains(&mut app, "id:settings-language-status-kind", "saved")?;
    assert_eq!(view_text(&app, "id:settings-title"), "Configuración");
    let first = SettingsDocument::decode(fake.writes()[0].request.bytes.as_bytes()).unwrap();
    let second = SettingsDocument::decode(fake.writes()[1].request.bytes.as_bytes()).unwrap();
    assert_eq!(
        first.locale(),
        nekooffice_localization::LocalePreference::Explicit(
            nekooffice_localization::LanguageTag::parse("ja").unwrap()
        )
    );
    assert_eq!(
        second.locale(),
        nekooffice_localization::LocalePreference::Explicit(
            nekooffice_localization::LanguageTag::parse("es").unwrap()
        )
    );
    Ok(())
}

#[test]
fn root_error_after_manual_choice_resets_to_system_read_only() -> Result<(), String> {
    let port = ScriptedPort::new(vec![candidate("en"), candidate("en")]);
    let (mut app, _fake, _lease) = start_locale_app(
        "locale-root-reset",
        port,
        vec![ReadStep::immediate(ReadReply::Absent)],
        vec![WriteStep::immediate(WriteReply::Refused(
            SettingsFileRefusal::UnsafeRoot,
        ))],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-ja")?;
    wait_text_contains(&mut app, "id:settings-status-kind", "root-unsafe")?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-system"))?
            .expect("system radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert!(!app.screen().enabled("id:settings-language-ja")?);
    Ok(())
}

#[test]
fn real_settings_file_persists_locale_and_restores_after_restart() -> Result<(), String> {
    let base = fresh_base("locale-real-restart");
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let props = AppProps::new(plan_for_base(&base_string(&base)), Arc::new(FsProbe))
        .with_verified_root_port(Arc::new(LinuxVerifiedRootPort::new()))
        .with_verified_root_seeds(0, seed)
        .with_system_locale_port(Arc::new(ScriptedPort::new(vec![candidate("en")])));
    let mut app = start_headless(props)?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-ja")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "saved")?;
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(settings_path(&base)).expect("settings file"))
            .expect("json");
    assert_eq!(saved["locale"], "ja");
    drop(app);

    let seed = next_generation_seed();
    let props = AppProps::new(plan_for_base(&base_string(&base)), Arc::new(FsProbe))
        .with_verified_root_port(Arc::new(LinuxVerifiedRootPort::new()))
        .with_verified_root_seeds(0, seed)
        .with_system_locale_port(Arc::new(ScriptedPort::new(vec![candidate("en")])));
    let mut restarted = start_headless(props)?;
    authorize_existing_root(&mut restarted)?;
    open_settings(&mut restarted)?;
    wait_text_contains(&mut restarted, "id:settings-title", "設定")?;
    assert_eq!(
        restarted
            .screen()
            .accessibility(Some("id:settings-language-ja"))?
            .expect("ja radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    Ok(())
}

#[test]
fn reselected_locale_while_colour_in_flight_writes_after_colour_saves() -> Result<(), String> {
    let colour_gate = Gate::new();
    let _release = ReleaseOnDrop(colour_gate.clone());
    let port = ScriptedPort::new(vec![candidate("en")]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-b1-reselect",
        port,
        vec![ReadStep::immediate(ReadReply::Absent)],
        vec![
            WriteStep::immediate(WriteReply::Refused(SettingsFileRefusal::Unavailable)),
            WriteStep {
                gate: Some(colour_gate.clone()),
                reply: WriteReply::Replaced(fake::baseline(2)),
            },
            WriteStep::immediate(WriteReply::Replaced(fake::baseline(3))),
        ],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-es")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "failed")?;
    wait_text_contains(&mut app, "id:settings-title", "Configuración")?;
    app.press("id:settings-color-light")?;
    assert!(colour_gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-language-ja")?;
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
    colour_gate.release();
    assert!(fake.wait_writes(3, Duration::from_secs(5)));
    wait_text_contains(&mut app, "id:settings-language-status-kind", "saved")?;
    assert_eq!(
        decode_write(&fake, 1).color_scheme(),
        ColorSchemeChoice::Light
    );
    assert_eq!(
        decode_write(&fake, 1).locale(),
        nekooffice_localization::LocalePreference::System
    );
    let last = decode_write(&fake, 2);
    assert_eq!(
        last.locale(),
        nekooffice_localization::LocalePreference::Explicit(
            nekooffice_localization::LanguageTag::parse("ja").unwrap()
        )
    );
    assert_eq!(last.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(view_text(&app, "id:settings-title"), "設定");
    Ok(())
}

#[test]
fn refused_locale_automatically_starts_pending_colour_then_retry_continues() -> Result<(), String> {
    let locale_gate = Gate::new();
    let _release = ReleaseOnDrop(locale_gate.clone());
    let port = ScriptedPort::new(vec![candidate("en")]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-b2-refused-schedule",
        port,
        vec![ReadStep::immediate(ReadReply::Absent)],
        vec![
            WriteStep {
                gate: Some(locale_gate.clone()),
                reply: WriteReply::Refused(SettingsFileRefusal::Unavailable),
            },
            WriteStep::immediate(WriteReply::Replaced(fake::baseline(2))),
            WriteStep::immediate(WriteReply::Replaced(fake::baseline(3))),
        ],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-ja")?;
    assert!(locale_gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-color-light")?;
    locale_gate.release();
    assert!(fake.wait_writes(2, Duration::from_secs(5)));
    wait_text_contains(&mut app, "id:settings-status-kind", "saved")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "failed")?;
    assert_eq!(
        decode_write(&fake, 1).color_scheme(),
        ColorSchemeChoice::Light
    );
    assert_eq!(
        decode_write(&fake, 1).locale(),
        nekooffice_localization::LocalePreference::System
    );
    assert!(app.screen().matches("id:settings-language-retry")?);
    app.press("id:settings-language-retry")?;
    assert!(fake.wait_writes(3, Duration::from_secs(5)));
    wait_text_contains(&mut app, "id:settings-language-status-kind", "saved")?;
    let retried = decode_write(&fake, 2);
    assert_eq!(retried.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(
        retried.locale(),
        nekooffice_localization::LocalePreference::Explicit(
            nekooffice_localization::LanguageTag::parse("ja").unwrap()
        )
    );
    Ok(())
}

#[test]
fn reconciled_old_failure_schedules_other_domain_pending() -> Result<(), String> {
    let write_gate = Gate::new();
    let _release = ReleaseOnDrop(write_gate.clone());
    let port = ScriptedPort::new(vec![candidate("en")]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-b2-reconcile-old-schedule",
        port,
        vec![
            ReadStep::immediate(ReadReply::Absent),
            ReadStep::immediate(ReadReply::Absent),
        ],
        vec![
            WriteStep {
                gate: Some(write_gate.clone()),
                reply: WriteReply::Unknown,
            },
            WriteStep::immediate(WriteReply::Replaced(fake::baseline(2))),
        ],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-ja")?;
    assert!(write_gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-color-light")?;
    write_gate.release();
    assert!(fake.wait_writes(2, Duration::from_secs(5)));
    wait_text_contains(&mut app, "id:settings-status-kind", "saved")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "failed")?;
    assert_eq!(
        decode_write(&fake, 1).color_scheme(),
        ColorSchemeChoice::Light
    );
    assert_eq!(
        decode_write(&fake, 1).locale(),
        nekooffice_localization::LocalePreference::System
    );
    Ok(())
}

#[test]
fn changed_refresh_adopts_uncontested_external_locale() -> Result<(), String> {
    let external = SettingsDocument::default()
        .with_color_scheme(ColorSchemeChoice::Light)
        .with_locale_tag("ja")
        .expect("tag")
        .encode()
        .unwrap()
        .into_bytes();
    let port = ScriptedPort::new(vec![candidate("en")]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-b3-changed-adopt",
        port,
        vec![
            ReadStep::immediate(ReadReply::Absent),
            ReadStep::immediate(ReadReply::Present {
                bytes: external,
                baseline: fake::baseline(2),
            }),
        ],
        vec![WriteStep::immediate(WriteReply::Refused(
            SettingsFileRefusal::Changed,
        ))],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-color-light")?;
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
    assert_eq!(fake.write_count(), 1);
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-ja"))?
            .expect("ja radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    Ok(())
}

#[test]
fn changed_refresh_keeps_newer_local_locale_pending_and_schedules_it() -> Result<(), String> {
    let colour_gate = Gate::new();
    let _release = ReleaseOnDrop(colour_gate.clone());
    let external = SettingsDocument::default()
        .with_color_scheme(ColorSchemeChoice::Light)
        .with_locale_tag("ja")
        .expect("tag")
        .encode()
        .unwrap()
        .into_bytes();
    let port = ScriptedPort::new(vec![candidate("en")]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-b3-changed-pending",
        port,
        vec![
            ReadStep::immediate(ReadReply::Absent),
            ReadStep::immediate(ReadReply::Present {
                bytes: external,
                baseline: fake::baseline(2),
            }),
        ],
        vec![
            WriteStep {
                gate: Some(colour_gate.clone()),
                reply: WriteReply::Refused(SettingsFileRefusal::Changed),
            },
            WriteStep::immediate(WriteReply::Replaced(fake::baseline(3))),
        ],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-color-light")?;
    assert!(colour_gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-language-es")?;
    wait_text_contains(&mut app, "id:settings-title", "Configuración")?;
    colour_gate.release();
    assert!(fake.wait_writes(2, Duration::from_secs(5)));
    wait_text_contains(&mut app, "id:settings-language-status-kind", "saved")?;
    assert_eq!(view_text(&app, "id:settings-title"), "Configuración");
    let second = decode_write(&fake, 1);
    assert_eq!(second.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(
        second.locale(),
        nekooffice_localization::LocalePreference::Explicit(
            nekooffice_localization::LanguageTag::parse("es").unwrap()
        )
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-es"))?
            .expect("es radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    Ok(())
}

#[test]
fn changed_refresh_encode_failure_marks_locale_not_global_status() -> Result<(), String> {
    let initial = padded_document(65_522);
    let refreshed = padded_document(65_536);
    let port = ScriptedPort::new(vec![candidate("en")]);
    let (mut app, _fake, _lease) = start_locale_app(
        "locale-b3-changed-failed",
        port,
        vec![
            ReadStep::immediate(ReadReply::Present {
                bytes: initial,
                baseline: fake::baseline(1),
            }),
            ReadStep::immediate(ReadReply::Present {
                bytes: refreshed,
                baseline: fake::baseline(2),
            }),
        ],
        vec![WriteStep::immediate(WriteReply::Refused(
            SettingsFileRefusal::Changed,
        ))],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-ja")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "failed")?;
    app.wait(Duration::from_millis(60))?;
    assert_eq!(
        view_text(&app, "id:settings-language-status-kind"),
        "failed"
    );
    assert_ne!(view_text(&app, "id:settings-status-kind"), "failed");
    assert_eq!(view_text(&app, "id:settings-status-kind"), "loaded");
    Ok(())
}

#[test]
fn root_invalid_presentation_resets_locale_and_disables_selector() -> Result<(), String> {
    let base = fresh_base("locale-root-invalid-presentation");
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let props = AppProps::new(plan_for_base(&base_string(&base)), Arc::new(FsProbe))
        .with_verified_root_port(Arc::new(LinuxVerifiedRootPort::new()))
        .with_verified_root_seeds(0, seed)
        .with_system_locale_port(Arc::new(ScriptedPort::new(vec![
            candidate("en"),
            candidate("en"),
        ])));
    let mut app = start_headless(props)?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-ja")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "saved")?;
    app.press("id:settings-close")?;
    app.wait_for_gone("id:settings-panel", Duration::from_secs(2))?;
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
    wait_text_contains(&mut app, "id:settings-status-kind", "root-invalid")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "root-invalid")?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:settings-language-system"))?
            .expect("system radio")
            .checked,
        Some(nsh_core::Checked::True)
    );
    assert!(!app.screen().enabled("id:settings-language-ja")?);
    Ok(())
}

#[test]
fn baseline_refresh_completion_auto_saves_locale_selected_during_refresh() -> Result<(), String> {
    let refresh_gate = Gate::new();
    let _release = ReleaseOnDrop(refresh_gate.clone());
    let external = SettingsDocument::default()
        .with_color_scheme(ColorSchemeChoice::Light)
        .encode()
        .unwrap()
        .into_bytes();
    let port = ScriptedPort::new(vec![candidate("en")]);
    let (mut app, fake, _lease) = start_locale_app(
        "locale-b2-baseline-untrusted-select",
        port,
        vec![
            ReadStep::immediate(ReadReply::Absent),
            ReadStep {
                gate: Some(refresh_gate.clone()),
                reply: ReadReply::Present {
                    bytes: external,
                    baseline: fake::baseline(2),
                },
            },
        ],
        vec![
            WriteStep::immediate(WriteReply::Refused(SettingsFileRefusal::Unavailable)),
            WriteStep::immediate(WriteReply::Refused(SettingsFileRefusal::Changed)),
            WriteStep::immediate(WriteReply::Replaced(fake::baseline(3))),
        ],
    )?;
    wait_text_contains(&mut app, "id:settings-title", "Settings")?;
    app.press("id:settings-language-es")?;
    wait_text_contains(&mut app, "id:settings-language-status-kind", "failed")?;
    app.press("id:settings-color-light")?;
    assert!(refresh_gate.wait_entered(Duration::from_secs(5)));
    app.press("id:settings-language-ja")?;
    wait_text_contains(&mut app, "id:settings-title", "設定")?;
    refresh_gate.release();
    assert!(fake.wait_writes(3, Duration::from_secs(5)));
    wait_text_contains(&mut app, "id:settings-language-status-kind", "saved")?;
    let last = decode_write(&fake, 2);
    assert_eq!(
        last.locale(),
        nekooffice_localization::LocalePreference::Explicit(
            nekooffice_localization::LanguageTag::parse("ja").unwrap()
        )
    );
    assert_eq!(last.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(view_text(&app, "id:settings-title"), "設定");
    Ok(())
}
