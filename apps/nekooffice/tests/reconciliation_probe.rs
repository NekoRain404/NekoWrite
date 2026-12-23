//! NKO-118/129 real-disk read-only probe for pending migration intent review.
//!
//! Every fixture is an exclusive directory under the project Cargo target and
//! never touches real XDG/user data. The probe drives the real
//! `LinuxMarkerSlotPort` through `PendingMigrationBinding` and the pure
//! `inspect_pending_migration` service. No commit port is ever bound or called
//! and the marker is never written by the service.
//!
//! Read-only evidence compares full fixture trees plus explicit marker/file
//! fingerprints (bytes, size, mode, mtime_ns, ctime_ns, inode, no atime). A
//! full recursive tree comparison also catches creation, deletion and rename
//! because parent directory mtime/ctime and entry sets would change; inotify is
//! not required for this proof.
//!
//! Not constructible with the real Linux adapter on this host and therefore
//! reported as blocked instead of faked: `SlotUnsupported` (no `openat2`),
//! `SlotUnavailable` (real EIO/ENOSPC), `Malformed` (requires a broken private
//! binding invariant; the public constructor rejects it and migration unit
//! tests cover it with a panic port), device nodes (never fabricated), and
//! permission-denial cases when running as euid 0. `mkfifo`/Unix-socket fixture
//! creation failures are likewise reported.

#![cfg(target_os = "linux")]

#[path = "reconciliation_probe/permission.rs"]
mod permission;
#[path = "reconciliation_probe/records.rs"]
mod records;
#[path = "reconciliation_probe/service_contract.rs"]
mod service_contract;
#[path = "reconciliation_probe/slot.rs"]
mod slot;
#[path = "reconciliation_probe/support.rs"]
mod support;
