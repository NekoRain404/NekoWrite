//! Root-bound save-history capability. No raw path or fd escapes; every
//! operation re-checks the authorized root before touching history data.

use std::ffi::OsString;
use std::os::fd::OwnedFd;

use nekooffice_storage::save_history::{HistoryRootEpoch, SaveHistoryPort};
use nekooffice_storage::selected_file::CancelFlag;
use rustix::fs::{FileType, flistxattr, fstat};
use rustix::process::geteuid;

use super::current;
use super::{RootCurrentState, RootIdentity, SettingsPortError, VerifiedRoot};

pub(crate) struct HistoryRoot {
    pub(crate) root_fd: OwnedFd,
    pub(crate) identity: RootIdentity,
    pub(crate) generation: super::VerificationGeneration,
    pub(crate) base: OsString,
    pub(crate) target_leaf: OsString,
    pub(crate) guard_leaves: [OsString; 2],
    pub(crate) record_bytes: Vec<u8>,
    pub(crate) base_identity: RootIdentity,
}

impl HistoryRoot {
    fn from_root(root: &VerifiedRoot) -> Result<Self, SettingsPortError> {
        let root_fd = root
            .root_fd
            .try_clone()
            .map_err(|_| SettingsPortError::Unavailable)?;
        Ok(Self {
            root_fd,
            identity: root.identity,
            generation: root.generation,
            base: root.base.clone(),
            target_leaf: root.target_leaf.clone(),
            guard_leaves: root.guard_leaves.clone(),
            record_bytes: root.record_bytes.clone(),
            base_identity: root.base_identity,
        })
    }

    pub(crate) fn root_safe(&self) -> bool {
        let Ok(stat) = fstat(&self.root_fd) else {
            return false;
        };
        if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
            || stat.st_uid != geteuid().as_raw()
            || (stat.st_mode & 0o7777) != 0o700
        {
            return false;
        }
        let mut xattrs = [0u8; 4096];
        match flistxattr(&self.root_fd, &mut xattrs[..]) {
            Ok(0) => true,
            // Any xattr, overflow or listxattr error means the root cannot be
            // proven free of ACLs/non-whitelisted metadata: fail closed.
            Ok(_) | Err(_) => false,
        }
    }

    pub(crate) fn current(&self) -> bool {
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

    pub(crate) fn check_epoch(&self, epoch: HistoryRootEpoch) -> Result<(), HistoryRootError> {
        if !self.root_safe() || !self.current() || epoch.get() != self.generation.get() {
            return Err(HistoryRootError::StaleRoot);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HistoryRootError {
    StaleRoot,
}

pub(crate) fn port_from_root(
    root: &VerifiedRoot,
) -> Result<Box<dyn SaveHistoryPort>, SettingsPortError> {
    let handle = HistoryRoot::from_root(root)?;
    Ok(crate::linux_save_history::LinuxSaveHistoryPort::from_root(
        handle,
    ))
}

#[allow(dead_code)]
pub(crate) fn cancel_is_cancelled(cancel: &CancelFlag) -> bool {
    cancel.is_cancelled()
}
