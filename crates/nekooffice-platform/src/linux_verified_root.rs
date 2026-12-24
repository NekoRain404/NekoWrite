//! Linux NKO-129/118/119 minimal authorized root hand-off adapter.
//!
//! Only the two narrow platform transactions in this module can issue a
//! [`VerifiedRoot`]. Creation shares the existing fresh-root create-only
//! transaction and retains its final opened directory fd; verification is
//! read-only and never returns `MayHaveChanged`. The handle holds an `OwnedFd`
//! but exposes neither the fd nor any raw path; currentness reopens only to
//! invalidate stale handles and never re-authorizes or re-targets I/O.

use std::fmt;
use std::num::NonZeroU64;
use std::os::fd::OwnedFd;

use nekooffice_storage::fresh_root::{CancelFlag, FreshRootDirectoryObservation, FreshRootRequest};
use rustix::fs::{FileType, Stat};
use rustix::process::geteuid;

mod create;
mod current;
pub(crate) mod history_file;
mod settings_file;
#[cfg(test)]
mod tests;
pub(crate) mod trash_file;
mod verify;

use nekooffice_storage::settings::SettingsFilePort;

/// Nonzero opaque generation supplied by the app's RootSession; zero is
/// unrepresentable and no constructor bypasses the check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerificationGeneration(NonZeroU64);

impl VerificationGeneration {
    pub fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Self)
    }

    pub fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootIdentity {
    dev: u64,
    ino: u64,
    uid: u32,
    mode: u32,
}

impl RootIdentity {
    pub fn dev(self) -> u64 {
        self.dev
    }

    pub fn ino(self) -> u64 {
        self.ino
    }

    pub fn uid(self) -> u32 {
        self.uid
    }

    pub fn mode(self) -> u32 {
        self.mode
    }

    pub(super) fn from_observation(observation: FreshRootDirectoryObservation) -> Self {
        Self {
            dev: observation.dev(),
            ino: observation.ino(),
            uid: observation.uid(),
            mode: observation.mode(),
        }
    }

    pub(super) fn from_stat(stat: &Stat) -> Option<Self> {
        if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
            return None;
        }
        Some(Self {
            dev: stat.st_dev,
            ino: stat.st_ino,
            uid: stat.st_uid,
            mode: stat.st_mode,
        })
    }
}

/// Session-scoped capability for exactly one opened root directory. It holds
/// the final `OwnedFd` and fixed raw positions only for currentness checks.
///
/// ```compile_fail,E0451
/// use nekooffice_platform::VerifiedRoot;
/// let _ = VerifiedRoot {
///     root_fd: todo!(), identity: todo!(), generation: todo!(),
///     base: todo!(), target_leaf: todo!(), guard_leaves: todo!(),
///     record_bytes: todo!(), base_identity: todo!(),
/// };
/// ```
///
/// ```compile_fail,E0277
/// fn requires_clone<T: Clone>() {}
/// requires_clone::<nekooffice_platform::VerifiedRoot>();
/// ```
///
/// ```compile_fail,E0277
/// fn requires_raw_fd<T: std::os::fd::AsRawFd>() {}
/// requires_raw_fd::<nekooffice_platform::VerifiedRoot>();
/// ```
pub struct VerifiedRoot {
    root_fd: OwnedFd,
    identity: RootIdentity,
    generation: VerificationGeneration,
    base: std::ffi::OsString,
    target_leaf: std::ffi::OsString,
    guard_leaves: [std::ffi::OsString; 2],
    record_bytes: Vec<u8>,
    base_identity: RootIdentity,
}

impl fmt::Debug for VerifiedRoot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "VerifiedRoot(generation={}, target_len={}, record_len={})",
            self.generation.get(),
            self.target_leaf.as_encoded_bytes().len(),
            self.record_bytes.len()
        )
    }
}

impl VerifiedRoot {
    pub fn generation(&self) -> VerificationGeneration {
        self.generation
    }

    pub fn identity(&self) -> RootIdentity {
        self.identity
    }

    /// Create a single-purpose settings port bound to this root generation.
    /// The port internally duplicates only the already-authorized root handle;
    /// no fd or raw path escapes the adapter and the old root stays owned here.
    ///
    /// ```compile_fail,E0277
    /// fn requires_raw_fd<T: std::os::fd::AsRawFd>() {}
    /// requires_raw_fd::<Box<dyn nekooffice_storage::settings::SettingsFilePort>>();
    /// ```
    ///
    /// ```compile_fail,E0277
    /// fn requires_clone<T: Clone>() {}
    /// requires_clone::<Box<dyn nekooffice_storage::settings::SettingsFilePort>>();
    /// ```
    pub fn trash_port(&self) -> Box<dyn crate::linux_trash::TrashPort> {
        crate::linux_trash::port_from_root(self)
    }

    pub fn settings_file_port(&self) -> Result<Box<dyn SettingsFilePort>, SettingsPortError> {
        settings_file::port_from_root(self)
    }

    /// Create a save-history port bound to this authorized root generation.
    pub fn save_history_port(
        &self,
    ) -> Result<Box<dyn nekooffice_storage::save_history::SaveHistoryPort>, SettingsPortError> {
        history_file::port_from_root(self)
    }

    pub(super) fn from_parts(
        root_fd: OwnedFd,
        identity: RootIdentity,
        generation: VerificationGeneration,
        base_identity: RootIdentity,
        request: &FreshRootRequest,
    ) -> Self {
        let guards = request.guard_leaves();
        Self {
            root_fd,
            identity,
            generation,
            base: request.base().to_os_string(),
            target_leaf: request.target_leaf().to_os_string(),
            guard_leaves: [guards[0].to_os_string(), guards[1].to_os_string()],
            record_bytes: request.record_bytes().to_vec(),
            base_identity,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootCurrentState {
    Current,
    Stale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPortError {
    Unavailable,
}

/// Finite platform refusal reasons. No raw path, OS error or bytes payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifiedRootRefusal {
    BaseMissing,
    BaseNotDirectory,
    BasePermissionDenied,
    BaseUnavailable,
    UnsafeBase,
    Unsupported,
    GuardPresent,
    AlreadyPresent,
    TargetMissing,
    TargetUnsafe,
    RecordInvalid,
    RecordMismatch,
    Cancelled,
    Unavailable,
}

#[derive(Debug)]
pub enum VerifiedRootOutcome {
    Authorized(VerifiedRoot),
    Refused(VerifiedRootRefusal),
    MayHaveChanged,
    Indeterminate,
}

/// Injected minimal root port. Calls keep no shared mutable transaction; a
/// nonzero generation is required and every failure returns no handle.
pub trait VerifiedRootPort: Send + Sync {
    fn create_fresh(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome;

    fn verify_existing(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome;

    fn check_current(&self, root: &VerifiedRoot) -> RootCurrentState;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxVerifiedRootPort;

impl LinuxVerifiedRootPort {
    pub fn new() -> Self {
        Self
    }
}

impl VerifiedRootPort for LinuxVerifiedRootPort {
    fn create_fresh(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        create::create_fresh(request, generation, cancel)
    }

    fn verify_existing(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        verify::verify_existing(request, generation, cancel)
    }

    fn check_current(&self, root: &VerifiedRoot) -> RootCurrentState {
        current::check_current(root)
    }
}

/// Fail-closed default adapter used by compositions that have no real port.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnavailableVerifiedRootPort;

impl UnavailableVerifiedRootPort {
    pub const fn new() -> Self {
        Self
    }
}

impl VerifiedRootPort for UnavailableVerifiedRootPort {
    fn create_fresh(
        &self,
        _request: &FreshRootRequest,
        _generation: VerificationGeneration,
        _cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        VerifiedRootOutcome::Refused(VerifiedRootRefusal::Unavailable)
    }

    fn verify_existing(
        &self,
        _request: &FreshRootRequest,
        _generation: VerificationGeneration,
        _cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        VerifiedRootOutcome::Refused(VerifiedRootRefusal::Unavailable)
    }

    fn check_current(&self, _root: &VerifiedRoot) -> RootCurrentState {
        RootCurrentState::Stale
    }
}

pub(super) fn owner_matches_euid(uid: u32) -> bool {
    uid == geteuid().as_raw()
}
