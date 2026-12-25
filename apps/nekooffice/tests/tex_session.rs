//! Memory-only LaTeX source tab: real Home/tab/editor/prompt paths.

#![cfg(target_os = "linux")]

use std::sync::Arc;
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "tex_session/create_edit.rs"]
mod create_edit;
#[path = "tex_session/ime.rs"]
mod ime;
#[path = "tex_session/prompt.rs"]
mod prompt;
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

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

fn start(locale: Arc<dyn SystemLocalePort>) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe).with_system_locale_port(locale);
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
