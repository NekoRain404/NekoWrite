//! Binds the fixed marker leaf to the existing create-only Linux commit port.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;

use nekooffice_storage::CommitPort;
use nekooffice_storage::migration_marker::{
    MIGRATION_MARKER_LEAF, MarkerSlotFailure, MarkerSlotRequest,
};
use rustix::io::Errno;

use super::open::{open_with, raw_openat2};
use crate::LinuxFileCommitPort;

pub(super) fn bind(
    request: &MarkerSlotRequest,
) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure> {
    bind_with(request, raw_openat2)
}

/// Open seam: a failed open returns before any commit port is constructed, so
/// an unsupported `openat2` never falls back to an unconstrained directory
/// handle and nothing is created or written here.
pub(super) fn bind_with(
    request: &MarkerSlotRequest,
    open: impl FnOnce(&OsStr) -> Result<OwnedFd, Errno>,
) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure> {
    let base_fd = open_with(request.base(), open)?;
    let port = LinuxFileCommitPort::from_directory(base_fd, MIGRATION_MARKER_LEAF)
        .map_err(|_| MarkerSlotFailure::Unavailable)?;
    // `LinuxFileCommitPort` owns only fds, maps and a Send test hook, so it
    // crosses thread boundaries safely when handed to the blocking worker.
    let port: Box<dyn CommitPort + Send> = Box::new(port);
    Ok(port)
}
