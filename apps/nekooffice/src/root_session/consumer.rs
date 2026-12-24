//! Settings-file consumer lease and the sole `VerifiedRoot::settings_file_port`
//! entry. The guard keeps the port and lease inseparable: dropping the guard
//! releases the RootSession consumer count, and no port handle can outlive it.

#[cfg(debug_assertions)]
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(debug_assertions)]
use std::sync::{Mutex, OnceLock};

use nekooffice_platform::VerifiedRoot;
use nekooffice_platform::settings::{
    SettingsCancelFlag, SettingsFilePort, SettingsReadOutcome, SettingsRootEpoch,
    SettingsWriteOutcome, SettingsWriteRequest,
};

pub struct SettingsConsumerGuard {
    port: Box<dyn SettingsFilePort>,
    root_epoch: SettingsRootEpoch,
    _lease: SettingsConsumerLease,
}

impl SettingsConsumerGuard {
    pub(crate) fn root_epoch(&self) -> SettingsRootEpoch {
        self.root_epoch
    }

    pub(crate) fn read(&self, cancel: &SettingsCancelFlag) -> SettingsReadOutcome {
        self.port.read(cancel)
    }

    pub(crate) fn write(
        &self,
        request: SettingsWriteRequest,
        cancel: &SettingsCancelFlag,
    ) -> SettingsWriteOutcome {
        self.port.write(request, cancel)
    }
}

struct SettingsConsumerLease {
    active: Arc<AtomicUsize>,
}

impl SettingsConsumerLease {
    fn acquire(active: Arc<AtomicUsize>) -> Option<Self> {
        active
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                count.checked_add(1)
            })
            .ok()?;
        Some(Self { active })
    }
}

impl Drop for SettingsConsumerLease {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(super) fn settings_consumer(
    root: &VerifiedRoot,
    active: &Arc<AtomicUsize>,
) -> Option<SettingsConsumerGuard> {
    let epoch = SettingsRootEpoch::new(root.generation().get())?;
    let lease = SettingsConsumerLease::acquire(Arc::clone(active))?;
    #[cfg(debug_assertions)]
    let port = match test_hooks::factory_for(epoch.get()) {
        Some(factory) => Some(factory()),
        None => root.settings_file_port().ok(),
    };
    #[cfg(not(debug_assertions))]
    let port = root.settings_file_port().ok();
    let port = port?;
    Some(SettingsConsumerGuard {
        port,
        root_epoch: epoch,
        _lease: lease,
    })
}

#[cfg(debug_assertions)]
mod test_hooks {
    use super::*;

    type PortFactory = Arc<dyn Fn() -> Box<dyn SettingsFilePort> + Send + Sync>;

    fn factories() -> &'static Mutex<HashMap<u64, PortFactory>> {
        static FACTORIES: OnceLock<Mutex<HashMap<u64, PortFactory>>> = OnceLock::new();
        FACTORIES.get_or_init(|| Mutex::new(HashMap::new()))
    }

    pub(super) fn factory_for(epoch: u64) -> Option<PortFactory> {
        factories().lock().ok()?.get(&epoch).cloned()
    }

    pub fn install_test_settings_port(epoch: u64, factory: PortFactory) {
        if let Ok(mut map) = factories().lock() {
            map.insert(epoch, factory);
        }
    }

    pub fn remove_test_settings_port(epoch: u64) {
        if let Ok(mut map) = factories().lock() {
            map.remove(&epoch);
        }
    }
}

#[cfg(debug_assertions)]
pub use test_hooks::{install_test_settings_port, remove_test_settings_port};
