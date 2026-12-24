//! Linux recycle-bin adapter inside the current VerifiedRoot's `trash/v1`.
//! Ordering is the safety property: durable captured copy, durable retire
//! intent, no-replace source quarantine, verify, unlink. Recovery re-runs the
//! same state table before every listing or action.

mod barrier;
mod capture;
#[cfg(test)]
mod crash_metadata_tests;
#[cfg(test)]
#[path = "linux_trash/crash_tests.rs"]
mod crash_tests;
mod delete;
mod fault;
mod recover;
mod recover_entry;
mod recover_helpers;
mod restore;
mod retire;
mod root;
#[cfg(test)]
mod test_support;
#[cfg(test)]
#[path = "linux_trash/tests.rs"]
mod tests;
mod xattrs;

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::selected_file::SelectedFileTarget;
use nekooffice_storage::trash::{Digest, SourceIdentity, TrashMeta, TrashState};

use crate::linux_verified_root::trash_file::TrashRoot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrashRefusal {
    OutsideRoot,
    Unsafe,
    StaleRoot,
    Unsupported,
    Cancelled,
    Exists,
    Changed,
    NotFound,
    Busy,
    Unavailable,
    Corrupt,
    PermissionDenied,
    CrossDevice,
    Unknown,
    NeedsAttention,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashEntryInfo {
    pub id: String,
    pub display_name: String,
    pub original_parent: String,
    pub deleted_at_unix_secs: u64,
    pub size: u64,
    pub state: TrashState,
    pub attention: Option<String>,
    pub quarantine_name: Option<String>,
    pub can_restore: bool,
    pub can_delete: bool,
}

pub struct TrashCaptureRequest {
    pub root_epoch: TrashRootEpoch,
    pub target: SelectedFileTarget,
    pub document_id: Option<String>,
}

/// Opaque proof that the payload, journal and entry directory are durable.
/// No constructor or field access exists outside the platform adapter.
pub struct TrashCaptured {
    root_epoch: TrashRootEpoch,
    entry_id: String,
    meta: TrashMeta,
    view: nekooffice_storage::trash::TrashView,
    _lease: barrier::BarrierLease,
}

impl std::fmt::Debug for TrashCaptured {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TrashCaptured(entry_id={}, state={:?})",
            self.entry_id, self.view.state
        )
    }
}

impl PartialEq for TrashCaptured {
    fn eq(&self, other: &Self) -> bool {
        self.root_epoch == other.root_epoch
            && self.entry_id == other.entry_id
            && self.meta == other.meta
            && self.view == other.view
    }
}

impl Eq for TrashCaptured {}

impl TrashCaptured {
    pub fn root_epoch(&self) -> TrashRootEpoch {
        self.root_epoch
    }
    pub fn entry_id(&self) -> &str {
        &self.entry_id
    }
    pub fn meta(&self) -> &TrashMeta {
        &self.meta
    }
}

/// Identity retained when publication fsync is uncertain. Reconcile must use
/// `entry_id` only; a display name collision with an older entry is never a
/// match for this attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashCaptureUnknown {
    pub entry_id: String,
    pub target: SelectedFileTarget,
    pub source: SourceIdentity,
    pub payload_sha256: Digest,
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, PartialEq, Eq)]
pub enum TrashCaptureOutcome {
    Captured(TrashCaptured),
    Refused(TrashRefusal),
    Unknown(TrashCaptureUnknown),
}

#[derive(Debug, PartialEq, Eq)]
pub enum TrashRetireOutcome {
    Retired,
    AbortedSourceKept,
    NeedsAttention(TrashRefusal),
    Refused(TrashRefusal),
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TrashRestoreOutcome {
    Restored { entry_id: String },
    Refused(TrashRefusal),
    NeedsAttention(TrashRefusal),
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TrashDeleteOutcome {
    Deleted { entry_id: String },
    Refused(TrashRefusal),
    NeedsAttention(TrashRefusal),
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TrashListOutcome {
    Listed(Vec<TrashEntryInfo>),
    Refused(TrashRefusal),
}

#[derive(Debug, PartialEq, Eq)]
pub enum TrashRecoverOutcome {
    Recovered,
    NeedsAttention,
    Refused(TrashRefusal),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrashRootEpoch(u64);
impl TrashRootEpoch {
    pub fn new(value: u64) -> Option<Self> {
        (value != 0).then_some(Self(value))
    }
    pub fn get(self) -> u64 {
        self.0
    }
}

pub trait TrashPort: Send + Sync {
    fn contains_target(&self, target: &SelectedFileTarget) -> bool;
    fn capture(&self, request: TrashCaptureRequest, cancel: &CancelFlag) -> TrashCaptureOutcome;
    fn retire(&self, captured: TrashCaptured, cancel: &CancelFlag) -> TrashRetireOutcome;
    fn restore(
        &self,
        entry_id: &str,
        root_epoch: TrashRootEpoch,
        cancel: &CancelFlag,
    ) -> TrashRestoreOutcome;
    fn delete_permanently(
        &self,
        entry_id: &str,
        root_epoch: TrashRootEpoch,
        cancel: &CancelFlag,
    ) -> TrashDeleteOutcome;
    fn list(&self, root_epoch: TrashRootEpoch) -> TrashListOutcome;
    fn recover(&self, root_epoch: TrashRootEpoch) -> TrashRecoverOutcome;
}

pub struct LinuxTrashPort {
    root: TrashRoot,
}

impl LinuxTrashPort {
    pub(crate) fn new(root: TrashRoot) -> Self {
        Self { root }
    }
}

pub fn port_from_root(root: &crate::VerifiedRoot) -> Box<dyn TrashPort> {
    let Some(trash_root) = TrashRoot::from_verified(root) else {
        return Box::new(UnavailableTrashPort);
    };
    Box::new(LinuxTrashPort::new(trash_root))
}

struct UnavailableTrashPort;

impl TrashPort for UnavailableTrashPort {
    fn contains_target(&self, _: &SelectedFileTarget) -> bool {
        false
    }
    fn capture(&self, _: TrashCaptureRequest, _: &CancelFlag) -> TrashCaptureOutcome {
        TrashCaptureOutcome::Refused(TrashRefusal::Unavailable)
    }
    fn retire(&self, _: TrashCaptured, _: &CancelFlag) -> TrashRetireOutcome {
        TrashRetireOutcome::Refused(TrashRefusal::StaleRoot)
    }
    fn restore(&self, _: &str, _: TrashRootEpoch, _: &CancelFlag) -> TrashRestoreOutcome {
        TrashRestoreOutcome::Refused(TrashRefusal::StaleRoot)
    }
    fn delete_permanently(&self, _: &str, _: TrashRootEpoch, _: &CancelFlag) -> TrashDeleteOutcome {
        TrashDeleteOutcome::Refused(TrashRefusal::StaleRoot)
    }
    fn list(&self, _: TrashRootEpoch) -> TrashListOutcome {
        TrashListOutcome::Refused(TrashRefusal::StaleRoot)
    }
    fn recover(&self, _: TrashRootEpoch) -> TrashRecoverOutcome {
        TrashRecoverOutcome::Refused(TrashRefusal::StaleRoot)
    }
}

impl LinuxTrashPort {
    fn lease(&self, epoch: TrashRootEpoch) -> Result<barrier::BarrierLease, TrashRefusal> {
        if self.root.generation().get() != epoch.get() || !self.root.is_current() {
            return Err(TrashRefusal::StaleRoot);
        }
        let identity = self.root.identity();
        barrier::acquire(identity.dev(), identity.ino()).ok_or(TrashRefusal::Busy)
    }

    fn recover_under_lease(&self, lease: &barrier::BarrierLease) -> Result<(), TrashRefusal> {
        let _ = lease;
        match recover::recover_all_locked(&self.root) {
            TrashRecoverOutcome::Recovered | TrashRecoverOutcome::NeedsAttention => Ok(()),
            TrashRecoverOutcome::Refused(refusal) => Err(refusal),
            TrashRecoverOutcome::Unknown => Err(TrashRefusal::Unknown),
        }
    }
}

impl TrashPort for LinuxTrashPort {
    fn contains_target(&self, target: &SelectedFileTarget) -> bool {
        root::relative_under_root(self.root.root_path(), target.as_os_str()).is_some()
    }
    fn capture(&self, request: TrashCaptureRequest, cancel: &CancelFlag) -> TrashCaptureOutcome {
        let lease = match self.lease(request.root_epoch) {
            Ok(lease) => lease,
            Err(refusal) => return TrashCaptureOutcome::Refused(refusal),
        };
        if let Err(refusal) = self.recover_under_lease(&lease) {
            return TrashCaptureOutcome::Refused(match refusal {
                TrashRefusal::Unknown => TrashRefusal::Unavailable,
                other => other,
            });
        }
        capture::capture(&self.root, request, cancel, lease)
    }
    fn retire(&self, captured: TrashCaptured, cancel: &CancelFlag) -> TrashRetireOutcome {
        if self.root.generation().get() != captured.root_epoch().get() || !self.root.is_current() {
            return TrashRetireOutcome::Refused(TrashRefusal::StaleRoot);
        }
        if captured.meta.data_root.dev != self.root.identity().dev()
            || captured.meta.data_root.ino != self.root.identity().ino()
        {
            return TrashRetireOutcome::Refused(TrashRefusal::StaleRoot);
        }
        retire::retire(&self.root, captured, cancel)
    }
    fn restore(
        &self,
        entry_id: &str,
        root_epoch: TrashRootEpoch,
        cancel: &CancelFlag,
    ) -> TrashRestoreOutcome {
        let lease = match self.lease(root_epoch) {
            Ok(lease) => lease,
            Err(refusal) => return TrashRestoreOutcome::Refused(refusal),
        };
        if let Err(refusal) = self.recover_under_lease(&lease) {
            return match refusal {
                TrashRefusal::Unknown => TrashRestoreOutcome::Unknown,
                other => TrashRestoreOutcome::Refused(other),
            };
        }
        restore::restore(&self.root, entry_id, cancel)
    }
    fn delete_permanently(
        &self,
        entry_id: &str,
        root_epoch: TrashRootEpoch,
        cancel: &CancelFlag,
    ) -> TrashDeleteOutcome {
        let lease = match self.lease(root_epoch) {
            Ok(lease) => lease,
            Err(refusal) => return TrashDeleteOutcome::Refused(refusal),
        };
        if let Err(refusal) = self.recover_under_lease(&lease) {
            return match refusal {
                TrashRefusal::Unknown => TrashDeleteOutcome::Unknown,
                other => TrashDeleteOutcome::Refused(other),
            };
        }
        delete::delete_permanently(&self.root, entry_id, cancel)
    }
    fn list(&self, root_epoch: TrashRootEpoch) -> TrashListOutcome {
        let lease = match self.lease(root_epoch) {
            Ok(lease) => lease,
            Err(refusal) => return TrashListOutcome::Refused(refusal),
        };
        let _ = lease;
        recover::list_after_recovery_locked(&self.root)
    }
    fn recover(&self, root_epoch: TrashRootEpoch) -> TrashRecoverOutcome {
        let lease = match self.lease(root_epoch) {
            Ok(lease) => lease,
            Err(refusal) => return TrashRecoverOutcome::Refused(refusal),
        };
        let _ = lease;
        recover::recover_all_locked(&self.root)
    }
}

pub(super) fn entry_info(id: &str, view: &nekooffice_storage::trash::TrashView) -> TrashEntryInfo {
    TrashEntryInfo {
        id: id.to_owned(),
        display_name: view.meta.display_name.clone(),
        original_parent: display_parent(&view.meta.original_parent),
        deleted_at_unix_secs: view.meta.deleted_at_unix_secs,
        size: view.meta.payload_len,
        state: view.state,
        attention: view.attention.clone(),
        quarantine_name: view
            .quarantine
            .as_ref()
            .map(|q| String::from_utf8_lossy(q).into_owned()),
        can_restore: view.restore_allowed(),
        can_delete: view.delete_allowed(),
    }
}

fn display_parent(parts: &[nekooffice_storage::trash::PathBytes]) -> String {
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        let Some(bytes) = part.to_bytes() else {
            return "[unreadable path]".to_owned();
        };
        let text = <std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes)
            .to_string_lossy()
            .into_owned();
        if i > 0 {
            out.push('/');
        }
        out.push_str(&text);
    }
    out
}
