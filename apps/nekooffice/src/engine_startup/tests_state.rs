//! Pure state machine, mapping and redaction unit tests.

use std::path::{Path, PathBuf};

use nekooffice_engine_pack::{
    BuildId, EngineId, Incompatibility, ManifestDecodeError, ManifestError, QueryError, ResourceId,
    ResourcePath, ResourceValidationFailure, Sha256Digest, TargetId, VersionToken,
};
use nekooffice_localization::MessageId;

use super::model::{
    EngineCapabilityState, EngineCheckOutcome, EngineDisabledReason, EnginePackStatus,
    EngineRootFailure, EngineStartupEntry, EngineStartupFailure, EngineStartupPlan,
    EngineStartupPlanError, EngineStartupTarget, EngineStartupTargetError,
};
use super::panel_copy;
use super::profile::slice_targets;
use super::state::{CompleteResult, EngineStartupCommand, EngineStartupState};
use crate::identity::package_root_from_exe;

fn targets() -> Vec<EngineStartupTarget> {
    slice_targets().expect("static profile")
}

fn startup() -> EngineStartupState {
    EngineStartupState::new(targets())
}

fn valid_outcome() -> EngineCheckOutcome {
    EngineCheckOutcome::Valid {
        version: VersionToken::parse("7.0.0-fixture").unwrap(),
        build_id: BuildId::parse("fixture-build-7").unwrap(),
    }
}

fn start(
    state: &mut EngineStartupState,
) -> (
    super::model::EngineStartupGeneration,
    nekooffice_engine_pack::CancelFlag,
    Vec<EngineStartupTarget>,
) {
    match state.root_ready_changed(true) {
        EngineStartupCommand::Start {
            generation,
            cancel,
            targets,
        } => (generation, cancel, targets),
        _ => panic!("expected Start"),
    }
}

fn engine_id(index: usize) -> EngineId {
    let targets = targets();
    targets[index].engine().clone()
}

#[test]
fn initial_and_root_ready_start_contract() {
    let mut state = startup();
    let snapshot = state.snapshot();
    assert_eq!(snapshot.generation(), None);
    assert!(!snapshot.root_ready());
    assert!(!snapshot.is_checking());
    for entry in snapshot.entries() {
        assert_eq!(
            entry.capability(),
            EngineCapabilityState::Disabled(EngineDisabledReason::WaitingForDataRoot)
        );
    }
    assert_eq!(
        state
            .snapshot()
            .capability_for(&EngineId::parse("unknown").unwrap()),
        EngineCapabilityState::Disabled(EngineDisabledReason::Unconfigured)
    );

    let (generation, cancel, started_targets) = start(&mut state);
    assert_eq!(generation.get(), 1);
    assert!(!cancel.is_cancelled());
    assert_eq!(started_targets.len(), 2);
    assert!(state.snapshot().is_checking());
    assert_eq!(state.snapshot().generation(), Some(generation));
    assert!(matches!(
        state.root_ready_changed(true),
        EngineStartupCommand::None
    ));
    assert!(!cancel.is_cancelled());
}

#[test]
fn cancel_uses_same_flag_and_stale_completion_is_ignored() {
    let mut state = startup();
    let (generation, cancel, _) = start(&mut state);
    let before = state.snapshot();
    match state.cancel() {
        EngineStartupCommand::Cancel { cancel: returned } => {
            assert!(returned.is_cancelled());
        }
        _ => panic!("expected Cancel"),
    }
    assert!(cancel.is_cancelled());
    assert_eq!(
        state.snapshot().entries()[0].status(),
        &EnginePackStatus::Cancelled { generation }
    );
    let after_cancel = state.snapshot();
    assert!(matches!(
        state.complete(generation, &engine_id(0), valid_outcome()),
        CompleteResult::Stale
    ));
    assert_eq!(state.snapshot(), after_cancel);
    assert_eq!(state.snapshot().generation(), Some(generation));
    assert_ne!(before, after_cancel);
}

#[test]
fn root_loss_resets_all_terminal_entries_and_old_completion_is_stale() {
    let mut state = startup();
    let (generation, _cancel, _) = start(&mut state);
    assert!(matches!(
        state.complete(generation, &engine_id(0), valid_outcome()),
        CompleteResult::Accepted { finished: false }
    ));
    assert!(matches!(
        state.complete(
            generation,
            &engine_id(1),
            EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryMissing)
        ),
        CompleteResult::Accepted { finished: true }
    ));
    assert!(matches!(
        state.root_ready_changed(false),
        EngineStartupCommand::None
    ));
    let snapshot = state.snapshot();
    assert_eq!(snapshot.generation(), None);
    assert!(!snapshot.root_ready());
    for entry in snapshot.entries() {
        assert_eq!(entry.status(), &EnginePackStatus::WaitingForDataRoot);
        assert_eq!(
            entry.capability(),
            EngineCapabilityState::Disabled(EngineDisabledReason::WaitingForDataRoot)
        );
    }
    assert!(matches!(
        state.complete(generation, &engine_id(0), valid_outcome()),
        CompleteResult::Stale
    ));
}

#[test]
fn root_loss_cancels_active_flag_and_retry_creates_new_flag() {
    let mut state = startup();
    let (generation, old_cancel, _) = start(&mut state);
    match state.root_ready_changed(false) {
        EngineStartupCommand::Cancel { cancel } => assert!(cancel.is_cancelled()),
        _ => panic!("expected Cancel"),
    }
    assert!(old_cancel.is_cancelled());
    assert!(matches!(
        state.complete(generation, &engine_id(0), valid_outcome()),
        CompleteResult::Stale
    ));
    let (new_generation, new_cancel, _) = start(&mut state);
    assert!(new_generation > generation);
    assert!(!new_cancel.is_cancelled());
    assert!(old_cancel.is_cancelled());
    assert!(matches!(state.retry(), EngineStartupCommand::None));
    assert!(matches!(
        state.complete(generation, &engine_id(0), valid_outcome()),
        CompleteResult::Stale
    ));
}

#[test]
fn retry_requires_terminal_state_and_is_idempotent_during_checking() {
    let mut state = startup();
    let (first, _, _) = start(&mut state);
    assert!(matches!(state.retry(), EngineStartupCommand::None));
    assert!(matches!(
        state.complete(first, &engine_id(0), valid_outcome()),
        CompleteResult::Accepted { finished: false }
    ));
    assert!(matches!(state.retry(), EngineStartupCommand::None));
    assert!(matches!(
        state.complete(
            first,
            &engine_id(1),
            EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryMissing)
        ),
        CompleteResult::Accepted { finished: true }
    ));
    match state.retry() {
        EngineStartupCommand::Start {
            generation,
            cancel,
            targets,
        } => {
            assert!(generation > first);
            assert!(!cancel.is_cancelled());
            assert_eq!(targets.len(), 2);
        }
        _ => panic!("expected retry Start"),
    }
    assert!(state.snapshot().is_checking());
}

#[test]
fn completion_order_duplicate_unknown_and_stale_are_deterministic() {
    let mut state = startup();
    let (generation, _, _) = start(&mut state);
    assert!(matches!(
        state.complete(generation, &engine_id(1), valid_outcome()),
        CompleteResult::Accepted { finished: false }
    ));
    assert!(matches!(
        state.complete(generation, &engine_id(1), valid_outcome()),
        CompleteResult::Stale
    ));
    assert!(matches!(
        state.complete(
            generation,
            &EngineId::parse("unknown").unwrap(),
            valid_outcome()
        ),
        CompleteResult::Stale
    ));
    assert!(matches!(
        state.complete(generation, &engine_id(0), valid_outcome()),
        CompleteResult::Accepted { finished: true }
    ));
    assert!(!state.snapshot().is_checking());
    assert_eq!(state.snapshot().generation(), Some(generation));
    assert!(matches!(
        state.complete(generation, &engine_id(0), valid_outcome()),
        CompleteResult::Stale
    ));
}

#[test]
fn generation_overflow_fails_closed_and_does_not_reenter() {
    let mut state = EngineStartupState::with_last_generation_seed(targets(), u64::MAX);
    assert!(matches!(
        state.root_ready_changed(true),
        EngineStartupCommand::None
    ));
    let snapshot = state.snapshot();
    assert_eq!(snapshot.generation(), None);
    assert!(snapshot.root_ready());
    assert!(!snapshot.is_checking());
    for entry in snapshot.entries() {
        assert_eq!(
            entry.status(),
            &EnginePackStatus::Failed {
                generation: None,
                failure: EngineStartupFailure::Exhausted
            }
        );
        assert_eq!(
            entry.capability(),
            EngineCapabilityState::Disabled(EngineDisabledReason::CheckStopped)
        );
    }
    assert!(matches!(
        state.root_ready_changed(true),
        EngineStartupCommand::None
    ));
    assert!(matches!(state.retry(), EngineStartupCommand::None));
    assert_eq!(state.snapshot(), snapshot);
}

#[test]
fn dispose_cancels_active_flag_keeps_snapshot_and_rejects_late_completion() {
    let mut state = startup();
    let (generation, cancel, _) = start(&mut state);
    let before = state.snapshot();
    match state.dispose() {
        EngineStartupCommand::Cancel { cancel: returned } => assert!(returned.is_cancelled()),
        _ => panic!("expected Cancel"),
    }
    assert!(cancel.is_cancelled());
    assert_eq!(state.snapshot(), before);
    assert!(matches!(
        state.complete(generation, &engine_id(0), valid_outcome()),
        CompleteResult::Stale
    ));
    assert_eq!(state.snapshot(), before);
    assert!(matches!(state.dispose(), EngineStartupCommand::None));
    assert!(matches!(
        state.root_ready_changed(false),
        EngineStartupCommand::None
    ));
    assert!(matches!(state.retry(), EngineStartupCommand::None));
    assert!(matches!(state.cancel(), EngineStartupCommand::None));
    assert_eq!(state.snapshot(), before);
}

#[test]
fn capability_never_enables_and_valid_requires_handshake_unavailable() {
    let mut state = startup();
    let (generation, _, _) = start(&mut state);
    state.complete(generation, &engine_id(0), valid_outcome());
    state.complete(generation, &engine_id(1), valid_outcome());
    let snapshot = state.snapshot();
    assert_eq!(snapshot.generation(), Some(generation));
    for entry in snapshot.entries() {
        assert_eq!(
            entry.capability(),
            EngineCapabilityState::Disabled(EngineDisabledReason::HandshakeUnavailable)
        );
        assert_eq!(snapshot.capability_for(entry.engine()), entry.capability());
    }
    assert!(matches!(
        entry_message_for_status(&EnginePackStatus::Failed {
            generation: None,
            failure: EngineStartupFailure::Stopped
        }),
        MessageId::EngineStatusStopped
    ));
}

fn entry_message_for_status(status: &EnginePackStatus) -> MessageId {
    let entry = EngineStartupEntry::new(
        EngineId::parse("office").unwrap(),
        MessageId::EngineStatusOffice,
        status.clone(),
    );
    panel_copy::entry_message_id(&entry)
}

#[test]
fn error_mapping_is_exact_for_root_manifest_incompatibility_resources_and_stopped() {
    let root_cases = [
        (
            EngineRootFailure::InvalidRoot,
            MessageId::EngineStatusRootUnavailable,
        ),
        (
            EngineRootFailure::NoManifests,
            MessageId::EngineStatusRootUnavailable,
        ),
        (
            EngineRootFailure::DuplicateEngine,
            MessageId::EngineStatusRootUnavailable,
        ),
        (EngineRootFailure::Missing, MessageId::EngineStatusMissing),
        (
            EngineRootFailure::NotDirectory,
            MessageId::EngineStatusMissing,
        ),
        (
            EngineRootFailure::UnsafePath,
            MessageId::EngineStatusRootUnsafe,
        ),
        (
            EngineRootFailure::PermissionDenied,
            MessageId::EngineStatusRootPermission,
        ),
        (
            EngineRootFailure::Unsupported,
            MessageId::EngineStatusRootUnsupported,
        ),
        (
            EngineRootFailure::Unavailable,
            MessageId::EngineStatusRootUnavailable,
        ),
    ];
    for (root, message) in root_cases {
        assert_eq!(panel_copy::root_failure_message(root), message);
        assert_eq!(
            panel_copy::failure_message(&EngineStartupFailure::Root(root)),
            message
        );
    }

    let package_path = ResourcePath::parse("share/nekooffice/pkg.bin").unwrap();
    assert_eq!(
        panel_copy::manifest_invalid_message(&ManifestDecodeError::Validation(
            ManifestError::DuplicateResourcePath {
                path: package_path.clone()
            }
        )),
        MessageId::EngineStatusCorrupt
    );
    assert_eq!(
        panel_copy::manifest_invalid_message(&ManifestDecodeError::Validation(
            ManifestError::TooLargeEncoding {
                encoded_len: 3,
                limit: 2
            }
        )),
        MessageId::EngineStatusTooLarge
    );
    assert_eq!(
        panel_copy::manifest_invalid_message(&ManifestDecodeError::TooLarge {
            actual: 3,
            limit: 2
        }),
        MessageId::EngineStatusTooLarge
    );
    assert_eq!(
        panel_copy::manifest_invalid_message(&ManifestDecodeError::UnsupportedSchema { found: 2 }),
        MessageId::EngineStatusIncompatible
    );
    assert_eq!(
        panel_copy::manifest_invalid_message(&ManifestDecodeError::InvalidUtf8),
        MessageId::EngineStatusCorrupt
    );
    assert_eq!(
        panel_copy::manifest_invalid_message(&ManifestDecodeError::InvalidJson),
        MessageId::EngineStatusCorrupt
    );

    let engine = EngineId::parse("office").unwrap();
    let resource = ResourceId::parse("r1").unwrap();
    let digest = Sha256Digest::parse(&"ab".repeat(32)).unwrap();
    let failures = [
        (
            ResourceValidationFailure::Missing {
                engine: engine.clone(),
                resource: resource.clone(),
            },
            MessageId::EngineStatusMissing,
        ),
        (
            ResourceValidationFailure::Unreadable {
                engine: engine.clone(),
                resource: resource.clone(),
            },
            MessageId::EngineStatusUnreadable,
        ),
        (
            ResourceValidationFailure::Rejected {
                engine: engine.clone(),
                resource: resource.clone(),
            },
            MessageId::EngineStatusResourceInvalid,
        ),
        (
            ResourceValidationFailure::SizeMismatch {
                engine: engine.clone(),
                resource: resource.clone(),
                expected: 1,
                actual: 2,
            },
            MessageId::EngineStatusResourceInvalid,
        ),
        (
            ResourceValidationFailure::DigestMismatch {
                engine: engine.clone(),
                resource: resource.clone(),
                expected: digest,
                actual: Sha256Digest::parse(&"cd".repeat(32)).unwrap(),
            },
            MessageId::EngineStatusResourceInvalid,
        ),
    ];
    for (failure, message) in failures {
        assert_eq!(
            panel_copy::failure_message(&EngineStartupFailure::ResourcesInvalid(failure)),
            message
        );
    }

    for incompatibility in [
        Incompatibility::EngineMismatch {
            expected: engine.clone(),
            found: EngineId::parse("other").unwrap(),
        },
        Incompatibility::TargetMismatch {
            expected: TargetId::parse("a").unwrap(),
            found: TargetId::parse("b").unwrap(),
        },
        Incompatibility::AbiMissing {
            required: nekooffice_engine_pack::AbiId::parse("abi").unwrap(),
        },
        Incompatibility::AbiVersionMismatch {
            abi: nekooffice_engine_pack::AbiId::parse("abi").unwrap(),
            expected: nekooffice_engine_pack::AbiVersion::new(1).unwrap(),
            found: nekooffice_engine_pack::AbiVersion::new(2).unwrap(),
        },
        Incompatibility::CapabilityMissing {
            required: nekooffice_engine_pack::CapabilityId::parse("cap").unwrap(),
        },
    ] {
        assert_eq!(
            panel_copy::failure_message(&EngineStartupFailure::Incompatible(incompatibility)),
            MessageId::EngineStatusIncompatible
        );
    }
    assert_eq!(
        panel_copy::failure_message(&EngineStartupFailure::Stopped),
        MessageId::EngineStatusStopped
    );
    assert_eq!(
        panel_copy::failure_message(&EngineStartupFailure::Exhausted),
        MessageId::EngineStatusStopped
    );

    let error = ManifestDecodeError::Validation(ManifestError::DuplicateResourcePath {
        path: package_path,
    });
    let debug = format!("{error:?}");
    assert!(debug.contains("share/nekooffice/pkg.bin"));
    assert!(!debug.contains("SECRET-ROOT-TOKEN"));
}

#[test]
fn plan_and_target_validation_and_debug_redaction() {
    let list = targets();
    assert_eq!(list[0].engine().as_str(), "office");
    assert_eq!(list[1].engine().as_str(), "tex");
    assert_eq!(list[0].label(), MessageId::EngineStatusOffice);
    assert_eq!(list[1].label(), MessageId::EngineStatusTex);
    assert_eq!(list[0].manifest().as_str(), "share/nekooffice/engine.json");
    assert_eq!(list[1].manifest().as_str(), "share/nekooffice/tex/tex.json");

    let query = list[0].query().clone();
    let err = EngineStartupTarget::new(
        EngineId::parse("tex").unwrap(),
        list[0].manifest().clone(),
        MessageId::EngineStatusTex,
        query,
    )
    .unwrap_err();
    assert!(matches!(
        err,
        EngineStartupTargetError::QueryEngineMismatch { .. }
    ));
    assert!(!err.to_string().is_empty());

    let empty =
        super::model::EngineStartupPlan::with_checker(std::sync::Arc::new(StubChecker), vec![])
            .unwrap_err();
    assert_eq!(empty, EngineStartupPlanError::NoTargets);
    let duplicate = EngineStartupPlan::with_checker(
        std::sync::Arc::new(StubChecker),
        vec![list[0].clone(), list[0].clone()],
    )
    .unwrap_err();
    assert_eq!(
        duplicate,
        EngineStartupPlanError::DuplicateEngine {
            engine: list[0].engine().clone()
        }
    );
    let plan =
        EngineStartupPlan::with_checker(std::sync::Arc::new(StubChecker), list.clone()).unwrap();
    let debug = format!("{plan:?}");
    assert!(debug.contains("target_count"));
    assert!(!debug.contains("SECRET-ROOT-TOKEN"));
    assert_eq!(plan.targets().len(), 2);
    let from_none =
        EngineStartupPlan::from_package_root(Some(PathBuf::from("/tmp/SECRET-ROOT-TOKEN")), list)
            .unwrap();
    assert!(!format!("{from_none:?}").contains("SECRET-ROOT-TOKEN"));
    let query_error: EngineStartupPlanError = QueryError::NoAbiContract.into();
    assert_eq!(
        query_error,
        EngineStartupPlanError::Query(QueryError::NoAbiContract)
    );
}

struct StubChecker;

impl super::model::EngineStartupChecker for StubChecker {
    fn begin_run(&self) -> std::sync::Arc<dyn super::model::EngineStartupCheckRun> {
        std::sync::Arc::new(StubRun)
    }
}

struct StubRun;

impl super::model::EngineStartupCheckRun for StubRun {
    fn check(
        &self,
        _target: &EngineStartupTarget,
        _cancel: &nekooffice_engine_pack::CancelFlag,
    ) -> EngineCheckOutcome {
        EngineCheckOutcome::Cancelled
    }
}

#[test]
fn package_root_from_exe_is_lexical_owned_and_rejects_invalid_shapes() {
    fn check(path: &str) -> Option<PathBuf> {
        package_root_from_exe(Path::new(path))
    }
    let owned: Option<PathBuf> = check("/usr/bin/nekooffice");
    assert_eq!(owned, Some(PathBuf::from("/usr")));
    assert_eq!(
        check("/opt/nekooffice/bin/nekooffice"),
        Some(PathBuf::from("/opt/nekooffice"))
    );
    assert_eq!(check("/usr/bin/../bin/nekooffice"), None);
    assert_eq!(check("/usr/bin/./nekooffice"), None);
    assert_eq!(check("bin/nekooffice"), None);
    assert_eq!(check("/nekooffice"), None);
    assert_eq!(check("/"), None);
    assert_eq!(check("/usr/bin/../nekooffice"), None);
}

#[test]
fn from_package_root_none_and_root_maps_unavailable() {
    let plan = EngineStartupPlan::from_package_root(None, targets()).unwrap();
    let run = plan.begin_run();
    let target = &targets()[0];
    assert_eq!(
        run.check(target, &nekooffice_engine_pack::CancelFlag::new()),
        EngineCheckOutcome::Failed(EngineStartupFailure::Root(EngineRootFailure::Unavailable))
    );
}

#[test]
fn wiring_none_app_props_pointer_identity_and_copy_contract() {
    fn assert_copy<T: Copy>() {}
    assert_copy::<crate::note::NoteUi>();
    assert!(super::wiring::build(None).is_none());
    let probe = crate::startup_migration::unavailable_probe();
    let base = || crate::AppProps::new(nekooffice_migration::StartupPlan::empty(), probe.clone());
    assert!(base() == base());
    let plan1 = std::sync::Arc::new(
        EngineStartupPlan::with_checker(std::sync::Arc::new(StubChecker), targets()).unwrap(),
    );
    let plan2 = std::sync::Arc::new(
        EngineStartupPlan::with_checker(std::sync::Arc::new(StubChecker), targets()).unwrap(),
    );
    let with_one = base().with_engine_startup(std::sync::Arc::clone(&plan1));
    let same_one = base().with_engine_startup(std::sync::Arc::clone(&plan1));
    let with_two = base().with_engine_startup(plan2);
    assert!(with_one == same_one);
    assert!(with_one != with_two);
    assert!(with_one != base());
}
