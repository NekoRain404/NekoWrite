//! Linux OS adapter for the NKO-118/129 migration intent marker slot.
//!
//! Every call opens the validated raw slot base exactly once with
//! `openat2(AT_FDCWD, base, O_RDONLY | O_DIRECTORY | O_CLOEXEC,
//! RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS)`; mount crossings stay
//! allowed so a separate data mount works, and any open failure fails closed
//! with the frozen errno classification instead of falling back to a plain
//! open or `read_dir`.
//!
//! `bind_commit_port` only consumes that directory handle to build the
//! existing create-only [`LinuxFileCommitPort`](crate::LinuxFileCommitPort)
//! bound to the fixed storage leaf; it never creates or writes anything.
//! `inspect` stays relative to the opened base fd, checks the leaf without
//! following symlinks, opens only regular files with `O_NONBLOCK|O_NOCTTY|
//! O_NOFOLLOW`, re-verifies the dev/ino identity, and reads at most
//! `MIGRATION_MARKER_MAX_FILE_BYTES + 1` bytes. It never parses the record
//! schema and never writes, fsyncs or deletes anything.

mod bind;
mod inspect;
mod open;
#[cfg(test)]
mod tests;

use nekooffice_storage::CommitPort;
use nekooffice_storage::migration_marker::{
    MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
};

/// Stateless Linux provider for the migration intent marker slot. Every call
/// opens its own base directory fd and keeps no environment, global or
/// migration state.
pub struct LinuxMarkerSlotPort;

impl LinuxMarkerSlotPort {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxMarkerSlotPort {
    fn default() -> Self {
        Self
    }
}

impl MarkerSlotPort for LinuxMarkerSlotPort {
    fn bind_commit_port(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure> {
        bind::bind(request)
    }

    fn inspect(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
        inspect::inspect(request)
    }
}
