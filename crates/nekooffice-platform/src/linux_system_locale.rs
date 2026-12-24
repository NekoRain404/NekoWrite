//! Linux system-language read adapter. It snapshots the relevant variables on
//! each call and never caches process locale or uses toolkit notifications.

use nekooffice_storage::settings::SettingsCancelFlag;

use crate::system_locale::{
    LocaleRefreshCapability, SystemLocaleEnv, SystemLocalePort, SystemLocaleRead,
    parse_system_locale,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxSystemLocalePort;

impl LinuxSystemLocalePort {
    pub const fn new() -> Self {
        Self
    }
}

impl SystemLocalePort for LinuxSystemLocalePort {
    fn read(&self, cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        let env = SystemLocaleEnv::from_lookup(|name| std::env::var_os(name));
        parse_system_locale(&env, cancel)
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}
