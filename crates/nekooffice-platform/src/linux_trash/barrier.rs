//! Process-wide single-transaction barrier keyed by the VerifiedRoot identity.
//! One move transaction spans capture and retire through the opaque proof; all
//! other operations acquire a lease for their whole call. Busy is returned
//! immediately instead of queueing a competing writer.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

struct RootBarrier {
    busy: AtomicBool,
}

pub(super) struct BarrierLease {
    barrier: Arc<RootBarrier>,
}

impl Drop for BarrierLease {
    fn drop(&mut self) {
        self.barrier.busy.store(false, Ordering::SeqCst);
    }
}

type BarrierTable = Mutex<HashMap<(u64, u64), Arc<RootBarrier>>>;

fn table() -> &'static BarrierTable {
    static TABLE: OnceLock<BarrierTable> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn acquire(dev: u64, ino: u64) -> Option<BarrierLease> {
    let barrier = {
        let mut map = table().lock().ok()?;
        Arc::clone(map.entry((dev, ino)).or_insert_with(|| {
            Arc::new(RootBarrier {
                busy: AtomicBool::new(false),
            })
        }))
    };
    barrier
        .busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .ok()?;
    Some(BarrierLease { barrier })
}
