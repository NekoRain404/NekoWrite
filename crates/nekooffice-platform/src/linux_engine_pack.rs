//! Linux read-only engine-pack discovery / resource-probe adapter.
//!
//! This is a reviewed platform seam with no production caller yet. A scope
//! holds one root directory descriptor opened once with `openat2`, so later
//! renames of the root path cannot redirect lookups. The adapter never starts
//! a process, verifies signatures, installs/activates/updates packs, writes
//! files, parses manifest JSON, or reads environment/global state.

use std::ffi::OsStr;
use std::fmt;
use std::os::fd::OwnedFd;

use nekooffice_engine_pack::{
    CancelFlag, DiscoveryOutcome, DiscoveryRequest, EngineId, EnginePackDiscoveryPort,
    EnginePackResourceProbePort, ResourcePath, ResourceProbeOutcome, ResourceProbeRequest,
};

mod discovery;
mod error;
mod open;
mod relative_file;
mod resource;
mod stat_signature;

#[cfg(test)]
mod test_seam;
#[cfg(test)]
use test_seam as seam;
#[cfg(not(test))]
mod no_faults {
    //! Production seam: `NoFaults` is the only implementation and reads no
    //! environment or global state.

    use super::Point;
    use rustix::io::Errno;

    pub(super) struct NoFaults;

    impl NoFaults {
        #[inline(always)]
        pub(super) fn errno<T>(
            &self,
            _: Point,
            f: impl FnOnce() -> Result<T, Errno>,
        ) -> Result<T, Errno> {
            f()
        }

        #[inline(always)]
        pub(super) fn action(&self, _: Point) {}
    }

    #[inline(always)]
    pub(super) fn errno<T>(point: Point, f: impl FnOnce() -> Result<T, Errno>) -> Result<T, Errno> {
        NoFaults.errno(point, f)
    }

    #[inline(always)]
    pub(super) fn action(point: Point) {
        NoFaults.action(point);
    }
}

#[cfg(not(test))]
use no_faults as seam;

#[cfg(test)]
mod unit_tests;

pub use error::LinuxEnginePackOpenError;

/// OS-boundary injection points used only by tests; production compiles the
/// no-op `NoFaults` seam and never keeps fault state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Point {
    RootOpen,
    RootFstat,
    LeafOpen,
    LeafFstat,
    AfterLeafOpen,
    AfterLeafFstat,
    BeforeChunk,
    AfterChunk,
    BeforePostFstat,
    PostFstat,
    AfterPostFstat,
    BeforeReresolve,
    ReresolveOpen,
    ReresolveFstat,
    AfterReresolve,
    AfterReresolveFstat,
    BeforeReturn,
}

/// Read-only handle bound to one root descriptor and engine manifest map.
pub struct LinuxEnginePackScope {
    root: OwnedFd,
    manifests: Vec<(EngineId, ResourcePath)>,
}

impl LinuxEnginePackScope {
    /// Open an absolute root and retain its directory descriptor. Lexically
    /// rejects empty, relative, NUL, `/`, trailing slash, and empty/`.`/`..`
    /// segments; non-UTF8 is accepted. No symlink/magic-link fallback.
    pub fn open(
        root: &OsStr,
        manifests: &[(EngineId, ResourcePath)],
    ) -> Result<Self, LinuxEnginePackOpenError> {
        if !open::valid_root(root) {
            return Err(LinuxEnginePackOpenError::InvalidRoot);
        }
        let entries = validated_manifests(manifests)?;
        let root_fd = open::open_root(root)?;
        Ok(Self {
            root: root_fd,
            manifests: entries,
        })
    }

    /// Consume an already-open directory descriptor after `fstat`
    /// verification. The descriptor is closed on error.
    pub fn from_directory(
        root: OwnedFd,
        manifests: &[(EngineId, ResourcePath)],
    ) -> Result<Self, LinuxEnginePackOpenError> {
        let entries = validated_manifests(manifests)?;
        open::validate_directory(&root)?;
        Ok(Self {
            root,
            manifests: entries,
        })
    }

    fn relative(&self, engine: &EngineId) -> Option<&ResourcePath> {
        self.manifests
            .iter()
            .find(|(mapped, _)| mapped == engine)
            .map(|(_, path)| path)
    }
}

fn validated_manifests(
    manifests: &[(EngineId, ResourcePath)],
) -> Result<Vec<(EngineId, ResourcePath)>, LinuxEnginePackOpenError> {
    if manifests.is_empty() {
        return Err(LinuxEnginePackOpenError::NoManifests);
    }
    let mut seen: Vec<&EngineId> = Vec::with_capacity(manifests.len());
    for (engine, _) in manifests {
        if seen.contains(&engine) {
            return Err(LinuxEnginePackOpenError::DuplicateEngine {
                engine: engine.clone(),
            });
        }
        seen.push(engine);
    }
    Ok(manifests.to_vec())
}

impl fmt::Debug for LinuxEnginePackScope {
    // Deliberately hide the root descriptor path; diagnostics only need the
    // number of configured manifest mappings.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LinuxEnginePackScope")
            .field("manifests", &self.manifests.len())
            .finish()
    }
}

impl EnginePackDiscoveryPort for LinuxEnginePackScope {
    fn discover(&self, request: &DiscoveryRequest, cancel: &CancelFlag) -> DiscoveryOutcome {
        discovery::discover(self, request, cancel)
    }
}

impl EnginePackResourceProbePort for LinuxEnginePackScope {
    fn probe(&self, request: &ResourceProbeRequest, cancel: &CancelFlag) -> ResourceProbeOutcome {
        resource::probe(self, request, cancel)
    }
}
