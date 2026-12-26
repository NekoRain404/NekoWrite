//! Read-only Linux engine startup checker over the NKO-119 scope adapter.

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use nekooffice_engine_pack::{
    CancelFlag, DiscoveryRequest, EngineId, PackCheckOutcome, ResourcePath, check_pack,
};
use nekooffice_platform::{LinuxEnginePackOpenError, LinuxEnginePackScope};

use super::model::{
    EngineCheckOutcome, EngineRootFailure, EngineStartupCheckRun, EngineStartupChecker,
    EngineStartupFailure, EngineStartupTarget,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RootLookupError {
    Cancelled,
    Failed(EngineRootFailure),
}

enum RootCache {
    Unopened,
    Opening,
    Done(Result<Arc<LinuxEnginePackScope>, EngineRootFailure>),
}

/// One root descriptor per generation: `state` only guards cache transitions;
/// the openat2 call and `check_pack` run outside the lock so both engines stay
/// concurrent and share the same anchored root inode.
struct SharedRoot {
    state: Mutex<RootCache>,
    wake: Condvar,
}

pub(super) struct LinuxEngineStartupChecker {
    package_root: Option<PathBuf>,
    manifests: Vec<(EngineId, ResourcePath)>,
}

impl LinuxEngineStartupChecker {
    pub(super) fn from_targets(
        package_root: Option<PathBuf>,
        targets: &[EngineStartupTarget],
    ) -> Self {
        let manifests = targets
            .iter()
            .map(|target| (target.engine().clone(), target.manifest().clone()))
            .collect();
        Self {
            package_root,
            manifests,
        }
    }
}

impl fmt::Debug for LinuxEngineStartupChecker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LinuxEngineStartupChecker")
            .field("package_root", &"<redacted>")
            .field("manifest_count", &self.manifests.len())
            .finish()
    }
}

impl EngineStartupChecker for LinuxEngineStartupChecker {
    fn begin_run(&self) -> Arc<dyn EngineStartupCheckRun> {
        Arc::new(LinuxEngineStartupCheckRun {
            package_root: self.package_root.clone(),
            manifests: self.manifests.clone(),
            shared: SharedRoot {
                state: Mutex::new(RootCache::Unopened),
                wake: Condvar::new(),
            },
            #[cfg(test)]
            root_open_calls: std::sync::atomic::AtomicUsize::new(0),
        })
    }
}

pub(super) struct LinuxEngineStartupCheckRun {
    package_root: Option<PathBuf>,
    manifests: Vec<(EngineId, ResourcePath)>,
    shared: SharedRoot,
    #[cfg(test)]
    root_open_calls: std::sync::atomic::AtomicUsize,
}

impl LinuxEngineStartupCheckRun {
    #[cfg(test)]
    pub(super) fn new_for_test(
        package_root: Option<PathBuf>,
        targets: &[EngineStartupTarget],
    ) -> Self {
        Self {
            package_root,
            manifests: targets
                .iter()
                .map(|target| (target.engine().clone(), target.manifest().clone()))
                .collect(),
            shared: SharedRoot {
                state: Mutex::new(RootCache::Unopened),
                wake: Condvar::new(),
            },
            root_open_calls: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

impl fmt::Debug for LinuxEngineStartupCheckRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LinuxEngineStartupCheckRun")
            .field("package_root", &"<redacted>")
            .field("manifest_count", &self.manifests.len())
            .finish()
    }
}

impl LinuxEngineStartupCheckRun {
    #[cfg(test)]
    pub(super) fn root_open_calls(&self) -> usize {
        self.root_open_calls
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Open (once) or reuse the generation's root scope. Cancellation is
    /// checked before the cache/open and again before every return; a
    /// cancelled open is never cached as a root failure. `wait_timeout`
    /// bounds waiter wake-up because `CancelFlag::cancel` has no notifier.
    fn root_scope(
        &self,
        cancel: &CancelFlag,
    ) -> Result<Arc<LinuxEnginePackScope>, RootLookupError> {
        if cancel.is_cancelled() {
            return Err(RootLookupError::Cancelled);
        }
        let mut guard = lock(&self.shared.state);
        loop {
            if cancel.is_cancelled() {
                return Err(RootLookupError::Cancelled);
            }
            match &*guard {
                RootCache::Done(Ok(scope)) => {
                    let scope = Arc::clone(scope);
                    drop(guard);
                    return if cancel.is_cancelled() {
                        Err(RootLookupError::Cancelled)
                    } else {
                        Ok(scope)
                    };
                }
                RootCache::Done(Err(failure)) => {
                    let failure = *failure;
                    drop(guard);
                    return if cancel.is_cancelled() {
                        Err(RootLookupError::Cancelled)
                    } else {
                        Err(RootLookupError::Failed(failure))
                    };
                }
                RootCache::Opening => {
                    let (next, _) = match self
                        .shared
                        .wake
                        .wait_timeout(guard, Duration::from_millis(25))
                    {
                        Ok(pair) => pair,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    guard = next;
                }
                RootCache::Unopened => {
                    *guard = RootCache::Opening;
                    drop(guard);
                    let result = match &self.package_root {
                        Some(root) => {
                            #[cfg(test)]
                            self.root_open_calls
                                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            LinuxEnginePackScope::open(root.as_os_str(), &self.manifests)
                                .map(Arc::new)
                                .map_err(map_root_error)
                        }
                        None => Err(EngineRootFailure::Unavailable),
                    };
                    let mut guard = lock(&self.shared.state);
                    if cancel.is_cancelled() {
                        *guard = RootCache::Unopened;
                        self.shared.wake.notify_all();
                        return Err(RootLookupError::Cancelled);
                    }
                    *guard = RootCache::Done(result);
                    self.shared.wake.notify_all();
                    let output = match &*guard {
                        RootCache::Done(Ok(scope)) => Ok(Arc::clone(scope)),
                        RootCache::Done(Err(failure)) => Err(RootLookupError::Failed(*failure)),
                        RootCache::Opening | RootCache::Unopened => {
                            unreachable!("root cache state was just stored")
                        }
                    };
                    drop(guard);
                    if cancel.is_cancelled() {
                        let mut guard = lock(&self.shared.state);
                        if matches!(&*guard, RootCache::Done(Err(_))) {
                            *guard = RootCache::Unopened;
                            self.shared.wake.notify_all();
                        }
                        return Err(RootLookupError::Cancelled);
                    }
                    return output;
                }
            }
        }
    }
}

impl EngineStartupCheckRun for LinuxEngineStartupCheckRun {
    fn check(&self, target: &EngineStartupTarget, cancel: &CancelFlag) -> EngineCheckOutcome {
        // Cancel must win over root-open failure and must not trigger openat2.
        if cancel.is_cancelled() {
            return EngineCheckOutcome::Cancelled;
        }
        let scope = match self.root_scope(cancel) {
            Ok(scope) => scope,
            Err(RootLookupError::Cancelled) => return EngineCheckOutcome::Cancelled,
            Err(RootLookupError::Failed(root)) => {
                if cancel.is_cancelled() {
                    return EngineCheckOutcome::Cancelled;
                }
                return EngineCheckOutcome::Failed(EngineStartupFailure::Root(root));
            }
        };
        if cancel.is_cancelled() {
            return EngineCheckOutcome::Cancelled;
        }
        run_with_scope(scope.as_ref(), target, cancel)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub(super) fn run_with_scope(
    scope: &LinuxEnginePackScope,
    target: &EngineStartupTarget,
    cancel: &CancelFlag,
) -> EngineCheckOutcome {
    let request = DiscoveryRequest::new(target.engine().clone());
    let outcome = check_pack(scope, scope, &request, target.query(), cancel);
    map_pack_check_outcome(outcome)
}

pub(super) fn map_pack_check_outcome(outcome: PackCheckOutcome) -> EngineCheckOutcome {
    match outcome {
        PackCheckOutcome::Valid(manifest) => EngineCheckOutcome::Valid {
            version: manifest.version().clone(),
            build_id: manifest.build_id().clone(),
        },
        PackCheckOutcome::Cancelled => EngineCheckOutcome::Cancelled,
        PackCheckOutcome::DiscoveryMissing => {
            EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryMissing)
        }
        PackCheckOutcome::DiscoveryUnreadable => {
            EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryUnreadable)
        }
        PackCheckOutcome::DiscoveryTooLarge { limit } => {
            EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryTooLarge { limit })
        }
        PackCheckOutcome::ManifestInvalid(error) => {
            EngineCheckOutcome::Failed(EngineStartupFailure::ManifestInvalid(error))
        }
        PackCheckOutcome::Incompatible(error) => {
            EngineCheckOutcome::Failed(EngineStartupFailure::Incompatible(error))
        }
        PackCheckOutcome::ResourcesInvalid(failure) => {
            EngineCheckOutcome::Failed(EngineStartupFailure::ResourcesInvalid(failure))
        }
    }
}

pub(super) fn map_root_error(error: LinuxEnginePackOpenError) -> EngineRootFailure {
    match error {
        LinuxEnginePackOpenError::InvalidRoot => EngineRootFailure::InvalidRoot,
        LinuxEnginePackOpenError::NoManifests => EngineRootFailure::NoManifests,
        LinuxEnginePackOpenError::DuplicateEngine { .. } => EngineRootFailure::DuplicateEngine,
        LinuxEnginePackOpenError::RootMissing => EngineRootFailure::Missing,
        LinuxEnginePackOpenError::RootNotDirectory => EngineRootFailure::NotDirectory,
        LinuxEnginePackOpenError::RootUnsafePath => EngineRootFailure::UnsafePath,
        LinuxEnginePackOpenError::RootPermissionDenied => EngineRootFailure::PermissionDenied,
        LinuxEnginePackOpenError::RootUnsupported => EngineRootFailure::Unsupported,
        LinuxEnginePackOpenError::RootUnavailable => EngineRootFailure::Unavailable,
    }
}
