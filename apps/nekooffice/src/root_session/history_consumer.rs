//! Save-history consumer lease. The guard owns the scoped port and the
//! RootSession consumer count, so neither can outlive the other.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nekooffice_platform::VerifiedRoot;
use nekooffice_platform::save_history::{HistoryRootEpoch, SaveHistoryPort};
use nsh_core::prelude::Stored;

use super::RootSession;

pub trait HistoryGuard: Send {
    fn port(&self) -> &dyn SaveHistoryPort;
    fn root_epoch(&self) -> HistoryRootEpoch;
}

pub trait HistoryAccess: Send + Sync {
    fn acquire(&self) -> Option<Box<dyn HistoryGuard>>;
}

pub struct UnavailableHistoryAccess;

impl HistoryAccess for UnavailableHistoryAccess {
    fn acquire(&self) -> Option<Box<dyn HistoryGuard>> {
        None
    }
}

pub trait HistoryProvider: Send + Sync {
    fn open(
        &self,
        root: &VerifiedRoot,
        epoch: HistoryRootEpoch,
    ) -> Option<Box<dyn SaveHistoryPort>>;
}

pub struct VerifiedRootHistoryProvider;

impl HistoryProvider for VerifiedRootHistoryProvider {
    fn open(
        &self,
        root: &VerifiedRoot,
        epoch: HistoryRootEpoch,
    ) -> Option<Box<dyn SaveHistoryPort>> {
        if epoch.get() != root.generation().get() {
            return None;
        }
        root.save_history_port().ok()
    }
}

pub struct HistoryConsumerGuard {
    port: Box<dyn SaveHistoryPort>,
    root_epoch: HistoryRootEpoch,
    _lease: HistoryConsumerLease,
}

impl HistoryConsumerGuard {
    pub fn port(&self) -> &dyn SaveHistoryPort {
        self.port.as_ref()
    }

    pub fn root_epoch(&self) -> HistoryRootEpoch {
        self.root_epoch
    }
}

impl HistoryGuard for HistoryConsumerGuard {
    fn port(&self) -> &dyn SaveHistoryPort {
        self.port.as_ref()
    }

    fn root_epoch(&self) -> HistoryRootEpoch {
        self.root_epoch
    }
}

struct HistoryConsumerLease {
    active: Arc<AtomicUsize>,
}

impl HistoryConsumerLease {
    fn acquire(active: Arc<AtomicUsize>) -> Option<Self> {
        active
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                count.checked_add(1)
            })
            .ok()?;
        Some(Self { active })
    }
}

impl Drop for HistoryConsumerLease {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(super) fn history_consumer(
    root: &VerifiedRoot,
    active: &Arc<AtomicUsize>,
    provider: Option<&Arc<dyn HistoryProvider>>,
) -> Option<HistoryConsumerGuard> {
    let epoch = HistoryRootEpoch::new(root.generation().get())?;
    let lease = HistoryConsumerLease::acquire(Arc::clone(active))?;
    let port = match provider {
        Some(provider) => provider.open(root, epoch),
        None => VerifiedRootHistoryProvider.open(root, epoch),
    }?;
    Some(HistoryConsumerGuard {
        port,
        root_epoch: epoch,
        _lease: lease,
    })
}

#[derive(Clone, Copy)]
pub struct RootSessionHistoryAccess {
    session: Stored<RootSession>,
}

impl RootSessionHistoryAccess {
    pub fn new(session: Stored<RootSession>) -> Self {
        Self { session }
    }
}

impl HistoryAccess for RootSessionHistoryAccess {
    fn acquire(&self) -> Option<Box<dyn HistoryGuard>> {
        self.session
            .with(|session| session.history_consumer())
            .map(|guard| Box::new(guard) as Box<dyn HistoryGuard>)
    }
}
