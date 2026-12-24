//! Single shared create-only worker lease for Save and Save a copy.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) struct FileWorkerLease(Arc<AtomicBool>);

impl FileWorkerLease {
    pub(crate) fn acquire(shared: Arc<AtomicBool>) -> Option<Self> {
        shared
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| Self(shared))
    }
}

impl Drop for FileWorkerLease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn lease_busy(shared: &Arc<AtomicBool>) -> bool {
    shared.load(Ordering::SeqCst)
}

/// Crate-visible lease acquisition for the recycle-bin worker.
pub(crate) struct FileWorkerLeaseForTrash(#[allow(dead_code)] FileWorkerLease);
impl FileWorkerLeaseForTrash {
    pub(crate) fn acquire(shared: Arc<AtomicBool>) -> Option<Self> {
        FileWorkerLease::acquire(shared).map(Self)
    }
}
