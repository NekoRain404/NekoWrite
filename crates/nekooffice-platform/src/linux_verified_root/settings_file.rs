//! Settings-file adapter bound to one authorized VerifiedRoot generation.
//! No path or fd leaves this module; all operations stay relative to the
//! duplicated root handle and re-check root currentness/mode before use.

use std::ffi::OsString;
use std::os::fd::OwnedFd;
use std::panic::{AssertUnwindSafe, catch_unwind};
#[cfg(test)]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_storage::settings::{
    SettingsBytes, SettingsCancelFlag, SettingsFileBaseline, SettingsFilePort, SettingsFileRefusal,
    SettingsReadOutcome, SettingsRootEpoch, SettingsWriteOutcome, SettingsWriteRequest,
};
use rustix::fs::{FileType, fstat};
use rustix::process::geteuid;

use super::SettingsPortError;
use super::current;
use super::{RootCurrentState, RootIdentity, VerifiedRoot};

mod read;
mod replace;
#[cfg(test)]
mod tests;

pub(super) const SETTINGS_LEAF: &str = "settings.json";
pub(super) const MAX_SETTINGS_BYTES: usize = 65536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SettingsPoint {
    CreateAfterTempWrite,
    CreateBeforeLink,
    CreateAfterLink,
    ReplaceAfterTempWrite,
    ReplaceBeforeBaselineRecheck,
    ReplaceBeforeRename,
    ReplaceAfterRename,
    ReplaceAfterDirSync,
    ReplaceBeforeReadback,
}

pub(super) struct SettingsPortImpl {
    pub(super) root_fd: OwnedFd,
    pub(super) identity: RootIdentity,
    pub(super) generation: super::VerificationGeneration,
    pub(super) base: OsString,
    pub(super) target_leaf: OsString,
    pub(super) guard_leaves: [OsString; 2],
    pub(super) record_bytes: Vec<u8>,
    pub(super) base_identity: RootIdentity,
    #[cfg(test)]
    pub(super) fail_temp_sync: AtomicBool,
    #[cfg(test)]
    pub(super) fail_root_fsync: AtomicBool,
}

pub(super) fn port_from_root(
    root: &VerifiedRoot,
) -> Result<Box<dyn SettingsFilePort>, SettingsPortError> {
    Ok(Box::new(port_impl_from_root(root)?))
}

pub(super) fn port_impl_from_root(
    root: &VerifiedRoot,
) -> Result<SettingsPortImpl, SettingsPortError> {
    let root_fd = root
        .root_fd
        .try_clone()
        .map_err(|_| SettingsPortError::Unavailable)?;
    Ok(SettingsPortImpl {
        root_fd,
        identity: root.identity,
        generation: root.generation,
        base: root.base.clone(),
        target_leaf: root.target_leaf.clone(),
        guard_leaves: root.guard_leaves.clone(),
        record_bytes: root.record_bytes.clone(),
        base_identity: root.base_identity,
        #[cfg(test)]
        fail_temp_sync: AtomicBool::new(false),
        #[cfg(test)]
        fail_root_fsync: AtomicBool::new(false),
    })
}

impl SettingsPortImpl {
    #[cfg(test)]
    pub(super) fn write_with_hook(
        &self,
        request: SettingsWriteRequest,
        cancel: &SettingsCancelFlag,
        hook: impl FnMut(SettingsPoint),
    ) -> SettingsWriteOutcome {
        match catch_unwind(AssertUnwindSafe(|| {
            write_impl_with_hook(self, request, cancel, hook)
        })) {
            Ok(outcome) => outcome,
            Err(_) => SettingsWriteOutcome::Unknown,
        }
    }

    pub(super) fn root_safe(&self) -> Result<(), SettingsFileRefusal> {
        let stat = fstat(&self.root_fd).map_err(|_| SettingsFileRefusal::Unavailable)?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
            || stat.st_uid != geteuid().as_raw()
            || (stat.st_mode & 0o7777) != 0o700
        {
            return Err(SettingsFileRefusal::UnsafeRoot);
        }
        Ok(())
    }

    pub(super) fn root_current(&self) -> bool {
        current::check_parts(
            &self.root_fd,
            self.identity,
            self.base_identity,
            &self.base,
            &self.target_leaf,
            &self.guard_leaves,
            &self.record_bytes,
        ) == RootCurrentState::Current
    }

    pub(super) fn check_root(&self) -> Result<(), SettingsFileRefusal> {
        self.root_safe()?;
        if !self.root_current() {
            return Err(SettingsFileRefusal::StaleRoot);
        }
        Ok(())
    }

    fn temp_sync_should_fail(&self) -> bool {
        #[cfg(test)]
        {
            self.fail_temp_sync.load(Ordering::SeqCst)
        }
        #[cfg(not(test))]
        {
            false
        }
    }

    fn root_fsync_should_fail(&self) -> bool {
        #[cfg(test)]
        {
            self.fail_root_fsync.load(Ordering::SeqCst)
        }
        #[cfg(not(test))]
        {
            false
        }
    }

    pub(super) fn check_before_publish(
        &self,
        cancel: &SettingsCancelFlag,
        root_epoch: SettingsRootEpoch,
    ) -> Result<(), SettingsFileRefusal> {
        if cancel.is_cancelled() {
            return Err(SettingsFileRefusal::Cancelled);
        }
        self.check_root()?;
        if root_epoch.get() != self.generation.get() {
            return Err(SettingsFileRefusal::StaleRoot);
        }
        Ok(())
    }
}

fn read_impl(port: &SettingsPortImpl, cancel: &SettingsCancelFlag) -> SettingsReadOutcome {
    if cancel.is_cancelled() {
        return SettingsReadOutcome::Refused(SettingsFileRefusal::Cancelled);
    }
    if let Err(reason) = port.check_root() {
        return SettingsReadOutcome::Refused(reason);
    }
    let outcome = read::read_existing(port, cancel);
    if matches!(outcome, SettingsReadOutcome::Present { .. }) && cancel.is_cancelled() {
        return SettingsReadOutcome::Refused(SettingsFileRefusal::Cancelled);
    }
    outcome
}

fn write_impl(
    port: &SettingsPortImpl,
    request: SettingsWriteRequest,
    cancel: &SettingsCancelFlag,
) -> SettingsWriteOutcome {
    write_impl_with_hook(port, request, cancel, |_| {})
}

fn write_impl_with_hook(
    port: &SettingsPortImpl,
    request: SettingsWriteRequest,
    cancel: &SettingsCancelFlag,
    mut hook: impl FnMut(SettingsPoint),
) -> SettingsWriteOutcome {
    if cancel.is_cancelled() {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled);
    }
    if let Err(reason) = port.check_root() {
        return SettingsWriteOutcome::Refused(reason);
    }
    if request.root_epoch.get() != port.generation.get() {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::StaleRoot);
    }
    if request.bytes.len() > MAX_SETTINGS_BYTES {
        return SettingsWriteOutcome::Refused(SettingsFileRefusal::TooLarge);
    }
    let root_epoch = request.root_epoch;
    match request.baseline {
        nekooffice_storage::settings::SettingsWriteBaseline::Absent => {
            replace::create_with_hook(port, &request.bytes, cancel, root_epoch, &mut hook)
        }
        nekooffice_storage::settings::SettingsWriteBaseline::Existing(expected) => {
            replace::replace_with_hook(
                port,
                &expected,
                &request.bytes,
                cancel,
                root_epoch,
                &mut hook,
            )
        }
    }
}

impl SettingsFilePort for SettingsPortImpl {
    fn read(&self, cancel: &SettingsCancelFlag) -> SettingsReadOutcome {
        match catch_unwind(AssertUnwindSafe(|| read_impl(self, cancel))) {
            Ok(outcome) => outcome,
            Err(_) => SettingsReadOutcome::Indeterminate,
        }
    }

    fn write(
        &self,
        request: SettingsWriteRequest,
        cancel: &SettingsCancelFlag,
    ) -> SettingsWriteOutcome {
        match catch_unwind(AssertUnwindSafe(|| write_impl(self, request, cancel))) {
            Ok(outcome) => outcome,
            Err(_) => SettingsWriteOutcome::Unknown,
        }
    }
}

fn next_settings_temp_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("settings.json.tmp.{}.{}", std::process::id(), serial)
}

fn baseline_from_stat(stat: &rustix::fs::Stat, sha256: [u8; 32]) -> SettingsFileBaseline {
    SettingsFileBaseline::from_parts(
        stat.st_dev,
        stat.st_ino,
        stat.st_uid,
        stat.st_mode,
        stat.st_nlink,
        stat.st_size.max(0) as u64,
        crate::linux_file_observation::stat_signature(stat),
        sha256,
    )
}

fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn settings_bytes(bytes: Vec<u8>) -> Result<SettingsBytes, SettingsFileRefusal> {
    SettingsBytes::new(bytes).map_err(|_| SettingsFileRefusal::TooLarge)
}
