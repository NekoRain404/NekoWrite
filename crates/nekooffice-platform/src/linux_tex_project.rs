//! Linux OS adapter for the NKO-106/107/119 read-only TeX project snapshot
//! port. Read-only; no writes, temporary files, renames, fsync or chmod.

mod config;
mod main;
mod mapping;
mod open;
#[cfg(test)]
mod tests;

/// OS-boundary points used only by test fault injection. Production builds
/// compile the no-op `fault` module below and never keep fault state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    RootOpen,
    RootAfterOpen,
    RootFstatStart,
    RootFstatEnd,
    MainRootOpen,
    MainRootAfterOpen,
    MainRootFstatStart,
    MainRootFstatEnd,
    ConfigStatat,
    ConfigOpen,
    ConfigAfterOpen,
    ConfigBeforeRead,
    ConfigAfterRead,
    ConfigFstatStart,
    ConfigFstatEnd,
    ConfigPostStatat,
    ConfigBeforePostStatat,
    TreeStat,
    TreeDirOpen,
    TreeDirFstat,
    TreeBeforeEntry,
    TreeAfterStat,
    MainOpen,
    MainFstatStart,
    MainAfterOpen,
    MainBeforeRead,
    MainFstatEnd,
    MainBeforeReresolve,
    MainReresolve,
    MainReresolveFstat,
}

#[cfg(test)]
mod fault;

#[cfg(not(test))]
mod fault {
    pub(super) use super::Fault;
    use rustix::io::Errno;

    #[inline(always)]
    pub(super) fn errno<T>(_: Fault, f: impl FnOnce() -> Result<T, Errno>) -> Result<T, Errno> {
        f()
    }

    #[inline(always)]
    pub(super) fn action(_: Fault) {}
}

mod tree;

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::tex_project::{
    TexProjectMainOutcome, TexProjectMainRequest, TexProjectPort, TexProjectSnapshotOutcome,
    TexProjectSnapshotRequest,
};

/// Stateless Linux provider for the read-only TeX project baseline port.
pub struct LinuxTexProjectPort;

impl LinuxTexProjectPort {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxTexProjectPort {
    fn default() -> Self {
        Self
    }
}

impl TexProjectPort for LinuxTexProjectPort {
    fn read_snapshot(
        &self,
        request: &TexProjectSnapshotRequest,
        cancel: &CancelFlag,
    ) -> TexProjectSnapshotOutcome {
        tree::snapshot(request, cancel)
    }

    fn read_main(
        &self,
        request: &TexProjectMainRequest,
        cancel: &CancelFlag,
    ) -> TexProjectMainOutcome {
        main::read_main(request, cancel)
    }
}
