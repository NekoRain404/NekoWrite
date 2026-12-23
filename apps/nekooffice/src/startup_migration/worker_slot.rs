//! Single in-flight blocking-worker slot shared by read-only checks and fresh
//! root creation.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Tokio blocking work cannot be aborted once it has started
/// (`JoinHandle::abort` does not stop it). One try-acquired lease bounds
/// in-flight workers; RAII releases the slot on normal return, error or panic.
pub(super) struct WorkerLease(Arc<AtomicBool>);

impl WorkerLease {
    pub(super) fn try_acquire(occupied: &Arc<AtomicBool>) -> Option<Self> {
        occupied
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
            .then(|| Self(Arc::clone(occupied)))
    }
}

impl Drop for WorkerLease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub(super) fn empty_worker_slot() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}
