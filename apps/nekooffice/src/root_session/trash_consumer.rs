//! Recycle-bin consumer lease bound to the authorized VerifiedRoot generation.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nekooffice_platform::trash::{TrashPort, TrashRootEpoch};
use nsh_core::prelude::Stored;

use super::RootSession;

pub trait TrashGuard: Send {
    fn port(&self) -> &dyn TrashPort;
    fn root_epoch(&self) -> TrashRootEpoch;
}

pub trait TrashAccess: Send + Sync {
    fn acquire(&self) -> Option<Box<dyn TrashGuard>>;
}

pub struct UnavailableTrashAccess;

impl TrashAccess for UnavailableTrashAccess {
    fn acquire(&self) -> Option<Box<dyn TrashGuard>> {
        None
    }
}

pub trait TrashProvider: Send + Sync {
    fn open(
        &self,
        root: &nekooffice_platform::VerifiedRoot,
        epoch: TrashRootEpoch,
    ) -> Option<Box<dyn TrashPort>>;
}

pub struct VerifiedRootTrashProvider;

impl TrashProvider for VerifiedRootTrashProvider {
    fn open(
        &self,
        root: &nekooffice_platform::VerifiedRoot,
        epoch: TrashRootEpoch,
    ) -> Option<Box<dyn TrashPort>> {
        if epoch.get() != root.generation().get() {
            return None;
        }
        Some(root.trash_port())
    }
}

pub struct TrashConsumerGuard {
    port: Box<dyn TrashPort>,
    root_epoch: TrashRootEpoch,
    _lease: TrashConsumerLease,
}

impl TrashConsumerGuard {
    pub fn port(&self) -> &dyn TrashPort {
        self.port.as_ref()
    }
    pub fn root_epoch(&self) -> TrashRootEpoch {
        self.root_epoch
    }
}

impl TrashGuard for TrashConsumerGuard {
    fn port(&self) -> &dyn TrashPort {
        self.port.as_ref()
    }
    fn root_epoch(&self) -> TrashRootEpoch {
        self.root_epoch
    }
}

struct TrashConsumerLease {
    active: Arc<AtomicUsize>,
}
impl TrashConsumerLease {
    fn acquire(active: Arc<AtomicUsize>) -> Option<Self> {
        active
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |count| {
                count.checked_add(1)
            })
            .ok()?;
        Some(Self { active })
    }
}
impl Drop for TrashConsumerLease {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(super) fn trash_consumer(
    root: &nekooffice_platform::VerifiedRoot,
    active: &Arc<AtomicUsize>,
    provider: Option<&Arc<dyn TrashProvider>>,
) -> Option<TrashConsumerGuard> {
    let epoch = TrashRootEpoch::new(root.generation().get())?;
    let lease = TrashConsumerLease::acquire(Arc::clone(active))?;
    let port = match provider {
        Some(provider) => provider.open(root, epoch),
        None => VerifiedRootTrashProvider.open(root, epoch),
    }?;
    Some(TrashConsumerGuard {
        port,
        root_epoch: epoch,
        _lease: lease,
    })
}

#[derive(Clone, Copy)]
pub struct RootSessionTrashAccess {
    session: Stored<RootSession>,
}
impl RootSessionTrashAccess {
    pub fn new(session: Stored<RootSession>) -> Self {
        Self { session }
    }
}
impl TrashAccess for RootSessionTrashAccess {
    fn acquire(&self) -> Option<Box<dyn TrashGuard>> {
        self.session
            .with(|session| session.trash_consumer())
            .map(|guard| Box::new(guard) as Box<dyn TrashGuard>)
    }
}
