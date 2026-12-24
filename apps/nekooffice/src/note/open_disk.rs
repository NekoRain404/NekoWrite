//! Disk-backed Markdown open flow: picker, bounded read worker and state.

mod flow;
mod state;

pub(crate) use state::{OpenDiskError, OpenKind, OpenPhase};

#[cfg(test)]
#[path = "open_disk/session_tests.rs"]
mod session_tests;
