//! Ordered guarded replacement transaction.
//!
//! Steps follow the frozen card: parent gate, target baseline verification,
//! 0600 old copy, 0600 candidate with preserved mode/owner, full re-check,
//! parent fsync, atomic `renameat`, fresh-path confirmation and only then
//! explicit old-copy cleanup. Any uncertainty after `renameat` is `Unknown`
//! and retains the old copy without retrying or writing a second time.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use nekooffice_storage::existing_file_replace::{
    ExistingFileReplaceOutcome as Outcome, ExistingFileReplaceRequest,
};
use nekooffice_storage::selected_file::{CancelFlag, CreatedFileBaseline};

use super::Env;
use super::mapping;
use super::open;
use super::target::{self, RenameRecheck};
use super::temp::{self, OldMetadata, TempGuard, TempKind};
#[cfg(test)]
use super::{HookPoint, OpenProbe, TargetPhase};

#[derive(Default)]
struct Transaction {
    old: Option<TempGuard>,
    new: Option<TempGuard>,
    publish_issued: bool,
}

impl Transaction {
    fn cleanup_pre_publish(&mut self) {
        if let Some(guard) = self.old.as_mut() {
            let _ = guard.cleanup_by_identity();
        }
        if let Some(guard) = self.new.as_mut() {
            let _ = guard.cleanup_by_identity();
        }
    }
}

fn open_initial(path: &OsStr, env: &mut Env) -> Result<OwnedFd, Outcome> {
    #[cfg(test)]
    {
        open::open_parent(path, OpenProbe::Initial, env)
    }
    #[cfg(not(test))]
    {
        open::open_parent(path, env)
    }
}

fn open_reverify(path: &OsStr, env: &mut Env) -> Result<OwnedFd, Outcome> {
    #[cfg(test)]
    {
        open::open_parent(path, OpenProbe::Reverify, env)
    }
    #[cfg(not(test))]
    {
        open::open_parent(path, env)
    }
}

fn open_post(path: &OsStr, env: &mut Env) -> Result<OwnedFd, Outcome> {
    #[cfg(test)]
    {
        open::open_parent(path, OpenProbe::Post, env)
    }
    #[cfg(not(test))]
    {
        open::open_parent(path, env)
    }
}

fn verify_reverify(
    parent_fd: &OwnedFd,
    leaf: &str,
    raw_path: &OsStr,
    parent_dev: u64,
    baseline: &CreatedFileBaseline,
    env: &mut Env,
) -> Result<(), Outcome> {
    #[cfg(test)]
    {
        target::verify_with_baseline(
            parent_fd,
            leaf,
            raw_path,
            parent_dev,
            baseline,
            TargetPhase::Reverify,
            env,
        )
    }
    #[cfg(not(test))]
    {
        target::verify_with_baseline(parent_fd, leaf, raw_path, parent_dev, baseline, env)
    }
}

pub(super) fn replace_existing(
    request: &ExistingFileReplaceRequest,
    cancel: &CancelFlag,
) -> Outcome {
    #[cfg(test)]
    {
        let mut hook = |_: HookPoint| {};
        let mut faults = super::TestFaults::default();
        let mut env = Env::with_faults(&mut hook, &mut faults);
        replace_guarded(request, cancel, &mut env)
    }
    #[cfg(not(test))]
    {
        let mut env = Env;
        replace_guarded(request, cancel, &mut env)
    }
}

#[cfg(test)]
pub(super) fn replace_with_env(
    request: &ExistingFileReplaceRequest,
    cancel: &CancelFlag,
    env: &mut Env,
) -> Outcome {
    replace_guarded(request, cancel, env)
}

fn replace_guarded(
    request: &ExistingFileReplaceRequest,
    cancel: &CancelFlag,
    env: &mut Env,
) -> Outcome {
    let mut tx = Transaction::default();
    match catch_unwind(AssertUnwindSafe(|| run(request, cancel, env, &mut tx))) {
        Ok(outcome) => outcome,
        Err(_) => {
            if !tx.publish_issued {
                tx.cleanup_pre_publish();
            }
            Outcome::Unknown
        }
    }
}

fn fail_pre(tx: &mut Transaction, outcome: Outcome) -> Outcome {
    tx.cleanup_pre_publish();
    outcome
}

fn run(
    request: &ExistingFileReplaceRequest,
    cancel: &CancelFlag,
    env: &mut Env,
    tx: &mut Transaction,
) -> Outcome {
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    #[cfg(test)]
    env.point(HookPoint::Entry);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }

    let leaf = request.target().leaf_str();
    let raw_path = request.target().as_os_str();
    let raw_parent = request.target().parent_raw();

    let parent_fd = match open_initial(raw_parent, env) {
        Ok(fd) => fd,
        Err(outcome) => return outcome,
    };
    #[cfg(test)]
    env.point(HookPoint::AfterParentOpen);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    let parent_info = match open::validate_parent(&parent_fd, env) {
        Ok(info) => info,
        Err(outcome) => return outcome,
    };
    #[cfg(test)]
    env.point(HookPoint::AfterParentValidated);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    let parent_dev = parent_info.dev;
    let parent_ino = parent_info.ino;
    let parent = Rc::new(parent_fd);

    let mut old_target = match target::read_initial_bytes(
        &parent,
        leaf,
        raw_path,
        parent_dev,
        request.baseline(),
        env,
    ) {
        Ok(target) => target,
        Err(outcome) => return outcome,
    };
    #[cfg(test)]
    env.point(HookPoint::AfterTargetRead);
    if cancel.is_cancelled() {
        return Outcome::Cancelled;
    }
    let Some(old_bytes) = old_target.bytes.take() else {
        return Outcome::Unknown;
    };
    let old_meta = OldMetadata {
        uid: old_target.stat.st_uid,
        gid: old_target.stat.st_gid,
        mode: old_target.stat.st_mode,
    };
    let old_fingerprint = old_target.fingerprint.clone();
    // Retain the verified old target fd for the whole transaction.
    let _old_target_fd = old_target;

    match temp::create_temp(&parent, TempKind::Old, request.attempt(), env) {
        Ok(guard) => tx.old = Some(guard),
        Err(outcome) => return outcome,
    }
    let old_guard = tx.old.as_mut().expect("old guard present");
    if let Err(outcome) = temp::write_old_copy(old_guard, &old_bytes, &old_fingerprint, env) {
        return fail_pre(tx, outcome);
    }
    #[cfg(test)]
    env.point(HookPoint::AfterOldCopyReady);
    if cancel.is_cancelled() {
        return fail_pre(tx, Outcome::Cancelled);
    }

    match temp::create_temp(&parent, TempKind::New, request.attempt(), env) {
        Ok(guard) => tx.new = Some(guard),
        Err(outcome) => return fail_pre(tx, outcome),
    }
    let new_guard = tx.new.as_mut().expect("new guard present");
    let candidate = match temp::prepare_candidate(new_guard, request.bytes(), &old_meta, env) {
        Ok(candidate) => candidate,
        Err(outcome) => return fail_pre(tx, outcome),
    };
    #[cfg(test)]
    env.point(HookPoint::AfterCandidateReady);
    if cancel.is_cancelled() {
        return fail_pre(tx, Outcome::Cancelled);
    }

    #[cfg(test)]
    env.point(HookPoint::BeforeReverify);
    if cancel.is_cancelled() {
        return fail_pre(tx, Outcome::Cancelled);
    }
    let reopened = match open_reverify(raw_parent, env) {
        Ok(fd) => fd,
        Err(outcome) => return fail_pre(tx, outcome),
    };
    let reopened_info = match open::validate_parent(&reopened, env) {
        Ok(info) => info,
        Err(outcome) => return fail_pre(tx, outcome),
    };
    if reopened_info.dev != parent_dev || reopened_info.ino != parent_ino {
        return fail_pre(tx, Outcome::Changed);
    }
    if let Err(outcome) = verify_reverify(
        &reopened,
        leaf,
        raw_path,
        parent_dev,
        request.baseline(),
        env,
    ) {
        return fail_pre(tx, outcome);
    }
    drop(reopened);
    #[cfg(test)]
    env.point(HookPoint::AfterReverify);
    if cancel.is_cancelled() {
        return fail_pre(tx, Outcome::Cancelled);
    }

    #[cfg(test)]
    env.point(HookPoint::BeforePrePublishFsync);
    if cancel.is_cancelled() {
        return fail_pre(tx, Outcome::Cancelled);
    }
    if temp::fsync_parent_pre(&parent, env).is_err() {
        return fail_pre(tx, Outcome::StageFailed);
    }
    #[cfg(test)]
    env.point(HookPoint::AfterPrePublishFsync);
    if cancel.is_cancelled() {
        return fail_pre(tx, Outcome::Cancelled);
    }
    #[cfg(test)]
    env.point(HookPoint::BeforeRename);
    if cancel.is_cancelled() {
        return fail_pre(tx, Outcome::Cancelled);
    }

    // From the moment renameat is invoked, a panic or any doubt preserves the
    // old copy and is reported as Unknown; never clean, retry or write again.
    if let Some(guard) = tx.old.as_mut() {
        guard.disarm();
    }
    if let Some(guard) = tx.new.as_mut() {
        guard.disarm();
    }
    tx.publish_issued = true;
    let new_name = tx.new.as_ref().expect("new guard present").name.clone();
    let rename_result = temp::rename_candidate(&parent, &new_name, leaf, env);
    #[cfg(test)]
    env.point(HookPoint::AfterRename);

    match rename_result {
        Ok(()) => {}
        Err(error) => {
            match target::classify_after_rename_error(
                &parent,
                leaf,
                raw_path,
                parent_dev,
                request.baseline(),
                &candidate,
                env,
            ) {
                RenameRecheck::NotPublished => {
                    return fail_pre(tx, mapping::rename_not_published_error(error));
                }
                RenameRecheck::Candidate => {}
                RenameRecheck::Unknown => return Outcome::Unknown,
            }
        }
    }

    if cancel.is_cancelled() {
        return Outcome::Unknown;
    }
    if temp::fsync_parent_post(&parent, env).is_err() {
        return Outcome::Unknown;
    }
    #[cfg(test)]
    env.point(HookPoint::AfterPostPublishFsync);
    if cancel.is_cancelled() {
        return Outcome::Unknown;
    }

    let fresh_parent = match open_post(raw_parent, env) {
        Ok(fd) => fd,
        Err(_) => return Outcome::Unknown,
    };
    let fresh_info = match open::validate_parent(&fresh_parent, env) {
        Ok(info) => info,
        Err(_) => return Outcome::Unknown,
    };
    if fresh_info.dev != parent_dev || fresh_info.ino != parent_ino {
        return Outcome::Unknown;
    }
    #[cfg(test)]
    env.point(HookPoint::AfterReopenParent);
    if cancel.is_cancelled() {
        return Outcome::Unknown;
    }

    let post = match target::verify_post_publish(
        &fresh_parent,
        leaf,
        raw_path,
        parent_dev,
        &candidate,
        env,
    ) {
        Ok(post) => post,
        Err(_) => return Outcome::Unknown,
    };
    if cancel.is_cancelled() {
        return Outcome::Unknown;
    }
    let baseline =
        match CreatedFileBaseline::new(target::target_identity_of(&post.stat), post.fingerprint) {
            Ok(baseline) => baseline,
            Err(_) => return Outcome::Unknown,
        };

    #[cfg(test)]
    env.point(HookPoint::BeforeOldCopyUnlink);
    if cancel.is_cancelled() {
        return Outcome::Unknown;
    }
    // Everything that can fail, cancel or panic happens before this final
    // unlock step; once old-copy cleanup is attempted the result is locked to
    // Replaced (residue on unlink failure does not turn success into Unknown).
    temp::unlink_old_after_success(tx.old.as_mut(), env);
    Outcome::Replaced { baseline }
}
