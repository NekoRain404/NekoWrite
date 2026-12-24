//! Linux guarded atomic replacement adapter for one already-bound file.
//!
//! The transaction is strictly parent-relative after one constrained
//! `openat2` directory open. It preserves a same-directory 0600 copy of the
//! old bytes before publishing a candidate through `renameat`, re-checks the
//! baseline immediately before publishing, and reports anything uncertain
//! after the rename is issued as `Unknown` without retrying or writing twice.
//! No path, file descriptor, byte, hash or OS error string leaves this module.

mod mapping;
mod open;
mod publish;
mod target;
mod temp;
#[cfg(test)]
mod tests;

use nekooffice_storage::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplacePort, ExistingFileReplaceRequest,
};
use nekooffice_storage::selected_file::CancelFlag;
#[cfg(test)]
use rustix::io::Errno;

/// Deterministic transaction boundaries used only by test hooks.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HookPoint {
    Entry,
    AfterParentOpen,
    AfterParentValidated,
    AfterTargetRead,
    AfterOldCopyReady,
    AfterCandidateReady,
    AfterCandidateHash,
    BeforeReverify,
    AfterReverify,
    BeforePrePublishFsync,
    AfterPrePublishFsync,
    BeforeRename,
    AfterRename,
    AfterPostPublishFsync,
    AfterReopenParent,
    AfterPostTargetOpen,
    AfterPostTargetRead,
    BeforeOldCopyUnlink,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenProbe {
    Initial,
    Reverify,
    Post,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TargetPhase {
    Initial,
    Reverify,
    Recheck,
    Post,
}

#[cfg(test)]
#[derive(Clone, Debug)]
pub(super) enum XattrQuery {
    Names(Vec<u8>),
    Error(Errno),
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RenameFault {
    Unapplied(Errno),
    Applied(Errno),
    RemovedTarget(Errno),
}

/// Internal-only fault/cancellation seam; compiled only for tests.
#[cfg(test)]
#[derive(Default)]
pub(super) struct TestFaults {
    pub(super) parent_open: Option<Errno>,
    pub(super) parent_fstat: Option<Errno>,
    pub(super) parent_fstatfs: Option<Result<u64, Errno>>,
    pub(super) parent_xattr: Option<XattrQuery>,
    pub(super) reverify_open: Option<Errno>,
    pub(super) post_reopen_parent: Option<Errno>,
    pub(super) target_stat: Option<Errno>,
    pub(super) target_open: Option<Errno>,
    pub(super) target_fstat: Option<Errno>,
    pub(super) target_fd_xattr: Option<XattrQuery>,
    pub(super) target_path_xattr: Option<XattrQuery>,
    pub(super) target_read: bool,
    pub(super) reverify_stat: Option<Errno>,
    pub(super) reverify_open_target: Option<Errno>,
    pub(super) reverify_fstat: Option<Errno>,
    pub(super) reverify_fd_xattr: Option<XattrQuery>,
    pub(super) reverify_path_xattr: Option<XattrQuery>,
    pub(super) reverify_read: bool,
    pub(super) old_create: Option<Errno>,
    pub(super) old_initial_fstat: Option<Errno>,
    pub(super) old_write: bool,
    pub(super) old_fsync: Option<Errno>,
    pub(super) old_xattr: Option<XattrQuery>,
    pub(super) candidate_create: Option<Errno>,
    pub(super) candidate_initial_fstat: Option<Errno>,
    pub(super) candidate_write: bool,
    pub(super) candidate_fsync_first: Option<Errno>,
    pub(super) candidate_fchown: Option<Errno>,
    pub(super) candidate_fchmod: Option<Errno>,
    pub(super) candidate_fsync_second: Option<Errno>,
    pub(super) candidate_xattr: Option<XattrQuery>,
    pub(super) pre_publish_fsync: Option<Errno>,
    pub(super) rename_fault: Option<RenameFault>,
    pub(super) post_publish_fsync: Option<Errno>,
    pub(super) post_stat: Option<Errno>,
    pub(super) post_open: Option<Errno>,
    pub(super) post_fstat: Option<Errno>,
    pub(super) post_fd_xattr: Option<XattrQuery>,
    pub(super) post_path_xattr: Option<XattrQuery>,
    pub(super) post_read: bool,
    pub(super) fail_old_unlink: bool,
    pub(super) fail_temp_cleanup: bool,
    pub(super) cancel_after_old_unlink: Option<CancelFlag>,
}

/// Per-call test environment: a hook plus optional scripted faults.
#[cfg(test)]
pub(super) struct Env<'a> {
    hook: &'a mut dyn FnMut(HookPoint),
    faults: Option<&'a mut TestFaults>,
}

#[cfg(test)]
impl<'a> Env<'a> {
    pub(super) fn with_faults(
        hook: &'a mut dyn FnMut(HookPoint),
        faults: &'a mut TestFaults,
    ) -> Self {
        Self {
            hook,
            faults: Some(faults),
        }
    }

    pub(super) fn point(&mut self, point: HookPoint) {
        (self.hook)(point);
    }

    pub(super) fn fault<T>(
        &mut self,
        pick: impl FnOnce(&mut TestFaults) -> Option<T>,
    ) -> Option<T> {
        self.faults.as_deref_mut().and_then(pick)
    }

    pub(super) fn flag(&mut self, pick: impl FnOnce(&mut TestFaults) -> bool) -> bool {
        self.faults.as_deref_mut().is_some_and(pick)
    }

    pub(super) fn target_stat_fault(&mut self, phase: TargetPhase) -> Option<Errno> {
        self.fault(|f| match phase {
            TargetPhase::Initial => f.target_stat.take(),
            TargetPhase::Reverify => f.reverify_stat.take(),
            TargetPhase::Recheck => None,
            TargetPhase::Post => f.post_stat.take(),
        })
    }

    pub(super) fn target_open_fault(&mut self, phase: TargetPhase) -> Option<Errno> {
        self.fault(|f| match phase {
            TargetPhase::Initial => f.target_open.take(),
            TargetPhase::Reverify => f.reverify_open_target.take(),
            TargetPhase::Recheck => None,
            TargetPhase::Post => f.post_open.take(),
        })
    }

    pub(super) fn target_fstat_fault(&mut self, phase: TargetPhase) -> Option<Errno> {
        self.fault(|f| match phase {
            TargetPhase::Initial => f.target_fstat.take(),
            TargetPhase::Reverify => f.reverify_fstat.take(),
            TargetPhase::Recheck => None,
            TargetPhase::Post => f.post_fstat.take(),
        })
    }

    pub(super) fn target_read_fault(&mut self, phase: TargetPhase) -> bool {
        self.flag(|f| match phase {
            TargetPhase::Initial => f.target_read,
            TargetPhase::Reverify => f.reverify_read,
            TargetPhase::Recheck => false,
            TargetPhase::Post => f.post_read,
        })
    }

    pub(super) fn target_xattr_fault(
        &mut self,
        phase: TargetPhase,
        path: bool,
    ) -> Option<XattrQuery> {
        self.fault(|f| match (phase, path) {
            (TargetPhase::Initial, false) => f.target_fd_xattr.take(),
            (TargetPhase::Initial, true) => f.target_path_xattr.take(),
            (TargetPhase::Reverify, false) => f.reverify_fd_xattr.take(),
            (TargetPhase::Reverify, true) => f.reverify_path_xattr.take(),
            (TargetPhase::Recheck, _) => None,
            (TargetPhase::Post, false) => f.post_fd_xattr.take(),
            (TargetPhase::Post, true) => f.post_path_xattr.take(),
        })
    }
}

/// Production environment carries no test hooks or fault state.
#[cfg(not(test))]
pub(super) struct Env;

/// Stateless Linux provider for guarded existing-file replacement.
pub struct LinuxExistingFileReplacePort;

impl LinuxExistingFileReplacePort {
    pub fn new() -> Self {
        Self
    }
}

impl Default for LinuxExistingFileReplacePort {
    fn default() -> Self {
        Self
    }
}

impl ExistingFileReplacePort for LinuxExistingFileReplacePort {
    fn replace_existing(
        &self,
        request: &ExistingFileReplaceRequest,
        cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        publish::replace_existing(request, cancel)
    }
}
