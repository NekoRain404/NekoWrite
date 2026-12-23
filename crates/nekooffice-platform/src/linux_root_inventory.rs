//! Linux OS adapter for the NKO-118/129 legacy-root read-only top-level
//! inventory port.
//!
//! Every call opens the absolute candidate root exactly once with
//! `openat2(AT_FDCWD, root, O_RDONLY | O_DIRECTORY | O_CLOEXEC,
//! RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS)`; mount crossings stay
//! allowed. Any open failure fails closed with the frozen errno classification
//! and never falls back to a plain open or `read_dir`.
//!
//! All enumeration and `statat(..., SYMLINK_NOFOLLOW)` calls stay relative to
//! that opened directory fd, so a replaced parent path or concurrent rename
//! cannot redirect the listing. Entries are metadata-only: no child is opened,
//! read, readlinked or recursed into, and this adapter returns only storage
//! DTOs without interpreting business mappings.

mod directory;
mod open;
#[cfg(test)]
mod tests;

use nekooffice_storage::root_inventory::{
    RootInventoryFailure, RootInventoryListing, RootInventoryPort, RootInventoryRequest,
};

/// Stateless Linux provider for the read-only legacy-root inventory protocol.
/// Every call opens its own directory fd and keeps no global or environment
/// state.
pub struct LinuxRootInventoryPort;

impl LinuxRootInventoryPort {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxRootInventoryPort {
    fn default() -> Self {
        Self
    }
}

impl RootInventoryPort for LinuxRootInventoryPort {
    fn list_top_level(
        &self,
        request: &RootInventoryRequest,
    ) -> Result<RootInventoryListing, RootInventoryFailure> {
        directory::list_root(request.root().as_os_str())
    }
}
