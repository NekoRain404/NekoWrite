//! Memory-only LaTeX source tab: real Home/tab/editor/prompt paths.

#![cfg(target_os = "linux")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::ExistingFileCheckPort;
use nekooffice_platform::SelectedFilePort;
use nekooffice_platform::existing_file_replace::ExistingFileReplacePort;
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "tex_session/copy.rs"]
mod copy;
#[path = "tex_session/copy_failures.rs"]
mod copy_failures;
#[path = "tex_session/copy_real.rs"]
mod copy_real;
#[path = "tex_session/copy_support.rs"]
mod copy_support;
#[path = "tex_session/create_edit.rs"]
mod create_edit;
#[path = "tex_session/ime.rs"]
mod ime;
#[path = "tex_session/layout.rs"]
mod layout;
#[path = "tex_session/open.rs"]
mod open;
#[path = "tex_session/open_locale.rs"]
mod open_locale;
#[path = "tex_session/open_stale.rs"]
mod open_stale;
#[path = "tex_session/outline.rs"]
mod outline;
#[path = "tex_session/overwrite.rs"]
mod overwrite;
#[path = "tex_session/overwrite_failures.rs"]
mod overwrite_failures;
#[path = "tex_session/overwrite_support.rs"]
mod overwrite_support;
#[path = "tex_session/prompt.rs"]
mod prompt;
#[path = "tex_session/save.rs"]
mod save;
#[path = "tex_session/save_failures.rs"]
mod save_failures;
#[path = "tex_session/save_support.rs"]
mod save_support;
#[path = "tex_session/shortcuts.rs"]
mod shortcuts;
#[path = "tex_session/support.rs"]
mod support;
#[path = "tex_session/tabs_close.rs"]
mod tabs_close;

struct FixedEnglish;

impl SystemLocalePort for FixedEnglish {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse("en").expect("tag"),
        ])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct FixedChinese;

impl SystemLocalePort for FixedChinese {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse("zh-CN").expect("tag"),
        ])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct FixedJapanese;

impl SystemLocalePort for FixedJapanese {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse("ja").expect("tag"),
        ])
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
        let tag = self.tag.lock().expect("locale tag").clone();
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse(&tag).expect("tag"),
        ])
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

fn start(locale: Arc<dyn SystemLocalePort>) -> Result<Headless, String> {
    start_sized(locale, 960.0, 640.0)
}

fn start_sized(
    locale: Arc<dyn SystemLocalePort>,
    width: f32,
    height: f32,
) -> Result<Headless, String> {
    start_full(locale, width, height, None, None, None)
}

fn start_mutable(tag: Arc<Mutex<String>>, calls: Arc<AtomicUsize>) -> Result<Headless, String> {
    start_sized(Arc::new(MutableLocale { tag, calls }), 960.0, 640.0)
}

fn switch_locale(tag: &Arc<Mutex<String>>, app: &mut Headless, locale: &str) -> Result<(), String> {
    *tag.lock().expect("locale tag") = locale.to_owned();
    app.set_environment("tex-locale-background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("tex-locale-active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    Ok(())
}

fn start_configured(
    locale: Arc<dyn SystemLocalePort>,
    width: f32,
    height: f32,
    ticket_seed: Option<u64>,
    sequence_seed: Option<(u64, u64)>,
) -> Result<Headless, String> {
    start_full(locale, width, height, ticket_seed, sequence_seed, None)
}

fn start_full(
    locale: Arc<dyn SystemLocalePort>,
    width: f32,
    height: f32,
    ticket_seed: Option<u64>,
    sequence_seed: Option<(u64, u64)>,
    save_port: Option<Arc<dyn SelectedFilePort>>,
) -> Result<Headless, String> {
    start_ports_full(
        locale,
        width,
        height,
        ticket_seed,
        sequence_seed,
        save_port,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn start_ports_full(
    locale: Arc<dyn SystemLocalePort>,
    width: f32,
    height: f32,
    ticket_seed: Option<u64>,
    sequence_seed: Option<(u64, u64)>,
    save_port: Option<Arc<dyn SelectedFilePort>>,
    existing_port: Option<Arc<dyn ExistingFileCheckPort>>,
    replace_port: Option<Arc<dyn ExistingFileReplacePort>>,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let mut props = AppProps::new(StartupPlan::empty(), probe).with_system_locale_port(locale);
    if let Some(seed) = ticket_seed {
        props = props.with_note_open_ticket_seed(seed);
    }
    if let Some((documents, displays)) = sequence_seed {
        props = props.with_note_sequence_seed(documents, displays);
    }
    if let Some(port) = save_port {
        props = props.with_selected_file_port(port);
    }
    if let Some(port) = existing_port {
        props = props.with_existing_file_port(port);
    }
    if let Some(port) = replace_port {
        props = props.with_existing_file_replace_port(port);
    }
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(height)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.answer_picks_myself();
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}
