//! OS-neutral font directory seam. Paths stay inside the adapter and never
//! appear in outcomes or snapshots.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::catalog::CatalogOutcome;
use crate::model::{FontFamilyName, FontSource};

#[derive(Clone, Debug, Default)]
pub struct CancelFlag {
    cancelled: std::sync::Arc<AtomicBool>,
}

impl CancelFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// There is no reliable cross-platform change subscription in this slice.
/// Initial reads and explicit foreground/manual refreshes are the whole
/// contract; adapters must not claim live monitoring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontRefreshCapability {
    InitialAndExplicitRefresh,
}

pub const REFRESH_CAPABILITY: FontRefreshCapability =
    FontRefreshCapability::InitialAndExplicitRefresh;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemCatalogRequest {
    /// Audit label only; adapters must not branch on display server state.
    pub explicit_refresh: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FamilyVerification {
    Verified,
    Missing,
    Unavailable,
    Cancelled,
}

/// Implementations are synchronous and must be called from a bounded worker,
/// never on the native UI thread.
pub trait FontCatalogPort: Send + Sync {
    fn scan(&self, request: &SystemCatalogRequest, cancel: &CancelFlag) -> CatalogOutcome;

    fn verify_family(
        &self,
        source: FontSource,
        family: &FontFamilyName,
        cancel: &CancelFlag,
    ) -> FamilyVerification;
}
