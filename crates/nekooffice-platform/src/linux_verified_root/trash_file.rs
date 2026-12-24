//! Capability copy of an authorized VerifiedRoot for the per-root recycle bin.
//! No raw path or fd escapes the platform crate; currentness reuses the same
//! verified-root checks as every other consumer.

use std::ffi::{OsStr, OsString};
use std::os::fd::OwnedFd;

use nekooffice_storage::fresh_root::FreshRootRequest;

use super::{RootCurrentState, RootIdentity, VerificationGeneration, VerifiedRoot, current};

pub(crate) struct TrashRoot {
    root_fd: OwnedFd,
    identity: RootIdentity,
    #[allow(dead_code)]
    generation: VerificationGeneration,
    base: OsString,
    base_identity: RootIdentity,
    target_leaf: OsString,
    guard_leaves: [OsString; 2],
    record_bytes: Vec<u8>,
    root_path: Vec<u8>,
}

impl TrashRoot {
    pub(crate) fn root_fd(&self) -> &OwnedFd {
        &self.root_fd
    }
    pub(crate) fn root_path(&self) -> &[u8] {
        &self.root_path
    }
    pub(crate) fn generation(&self) -> VerificationGeneration {
        self.generation
    }
    pub(crate) fn identity(&self) -> RootIdentity {
        self.identity
    }

    pub(crate) fn is_current(&self) -> bool {
        matches!(
            current::check_parts(
                &self.root_fd,
                self.identity,
                self.base_identity,
                &self.base,
                &self.target_leaf,
                &self.guard_leaves,
                &self.record_bytes,
            ),
            RootCurrentState::Current
        )
    }

    pub(crate) fn from_verified(root: &VerifiedRoot) -> Option<Self> {
        let root_fd = root.root_fd.try_clone().ok()?;
        let mut root_path = Vec::new();
        let join = |a: &OsStr, b: &OsStr, out: &mut Vec<u8>| {
            use std::os::unix::ffi::OsStrExt;
            out.extend_from_slice(a.as_bytes());
            if !out.ends_with(b"/") {
                out.push(b'/');
            }
            out.extend_from_slice(b.as_bytes());
        };
        let base = root.base.clone();
        let target_leaf = root.target_leaf.clone();
        join(&base, &target_leaf, &mut root_path);
        Some(Self {
            root_fd,
            identity: root.identity,
            generation: root.generation,
            base,
            base_identity: root.base_identity,
            target_leaf,
            guard_leaves: root.guard_leaves.clone(),
            record_bytes: root.record_bytes.clone(),
            root_path,
        })
    }
}

// Keep FreshRootRequest imported for the same compile-time shape as create.
#[allow(dead_code)]
fn _request_shape(_: &FreshRootRequest) {}
