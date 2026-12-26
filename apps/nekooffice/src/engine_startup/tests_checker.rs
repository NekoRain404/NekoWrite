//! Unit tests for the real Linux checker, sharing and error mapping.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_engine_pack::{
    BuildId, BuildTime, EngineId, EnginePackManifest, ManifestDecodeError, ManifestError,
    ManifestParts, PackCheckOutcome, ResourceEntry, ResourceId, ResourceKind, ResourcePath,
    ResourceValidationFailure, Sha256Digest, SourceCommit, TargetId, VersionToken,
};
use nekooffice_localization::MessageId;
use nekooffice_platform::{LinuxEnginePackOpenError, LinuxEnginePackScope};

use super::linux_checker::{
    LinuxEngineStartupCheckRun, LinuxEngineStartupChecker, map_pack_check_outcome, map_root_error,
    run_with_scope,
};
use super::model::{
    EngineCapabilityState, EngineCheckOutcome, EngineDisabledReason, EnginePackStatus,
    EngineRootFailure, EngineStartupCheckRun, EngineStartupEntry, EngineStartupFailure,
    EngineStartupGeneration, EngineStartupPlan, EngineStartupSnapshot, EngineStartupTarget,
};
use super::panel_copy;
use super::profile::slice_targets;

static NEXT: AtomicU64 = AtomicU64::new(0);
const WORKER_BYTES: &[u8] = b"engine-startup-fixture-worker";
const WORKER_DIGEST: &str = "abbe9b38a5d5967f1045af7ed0a24a323266e8b47c59519909588a67a0c9b5ec";

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let base = std::env::var_os("CARGO_TARGET_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .expect("apps dir")
                    .join("desktop/src-tauri/target")
            });
        let root = base.join(format!(
            "nko-engine-startup-unit-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("fixture root");
        Self { root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.path(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("fixture parent");
        }
        fs::write(path, bytes).expect("fixture write");
    }

    fn write_valid_pack(&self, targets: &[EngineStartupTarget]) {
        self.write("bin/worker", WORKER_BYTES);
        for target in targets {
            let manifest = manifest_for(target);
            self.write(target.manifest().as_str(), &manifest.encode_canonical());
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::set_permissions(
            &self.root,
            <fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700),
        );
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn targets() -> Vec<EngineStartupTarget> {
    slice_targets().expect("static profile")
}

fn manifest_for(target: &EngineStartupTarget) -> EnginePackManifest {
    let query = target.query();
    let resource = ResourceEntry::new(
        ResourceId::parse("r1").unwrap(),
        ResourceKind::Data,
        ResourcePath::parse("bin/worker").unwrap(),
        WORKER_BYTES.len() as u64,
        Sha256Digest::parse(WORKER_DIGEST).unwrap(),
    );
    EnginePackManifest::new(ManifestParts::new(
        target.engine().clone(),
        VersionToken::parse("7.0.0-fixture").unwrap(),
        BuildId::parse("fixture-build-7").unwrap(),
        SourceCommit::parse("0123456789abcdef0123456789abcdef01234567").unwrap(),
        BuildTime::parse("2026-01-02T03:04:05Z").unwrap(),
        vec![],
        query.target().clone(),
        query.abi().to_vec(),
        query.required_capabilities().to_vec(),
        vec![resource],
    ))
    .expect("fixture manifest")
}

fn manifests(targets: &[EngineStartupTarget]) -> Vec<(EngineId, ResourcePath)> {
    targets
        .iter()
        .map(|target| (target.engine().clone(), target.manifest().clone()))
        .collect()
}

#[test]
fn pre_cancel_never_opens_root_or_caches_root_failure() {
    let list = targets();
    let fixture = Fixture::new("pre-cancel");
    let missing = fixture.root.join("missing");
    for root in [Some(missing), Some(fixture.root.clone())] {
        let run = LinuxEngineStartupCheckRun::new_for_test(root, &list);
        let cancel = nekooffice_engine_pack::CancelFlag::new();
        cancel.cancel();
        assert_eq!(run.check(&list[0], &cancel), EngineCheckOutcome::Cancelled);
        assert_eq!(run.root_open_calls(), 0);
    }
}

#[test]
fn root_open_failure_is_cached_per_run_and_new_run_retries() {
    let list = targets();
    let fixture = Fixture::new("root-cache");
    let pack = fixture.root.join("pack");
    let run = LinuxEngineStartupCheckRun::new_for_test(Some(pack.clone()), &list);
    let cancel = nekooffice_engine_pack::CancelFlag::new();
    for target in &list {
        assert_eq!(
            run.check(target, &cancel),
            EngineCheckOutcome::Failed(EngineStartupFailure::Root(EngineRootFailure::Missing))
        );
    }
    assert_eq!(run.root_open_calls(), 1);
    fixture.write("pack/bin/worker", WORKER_BYTES);
    for target in &list {
        let manifest = manifest_for(target);
        fixture.write(
            &format!("pack/{}", target.manifest().as_str()),
            &manifest.encode_canonical(),
        );
    }
    let retry = LinuxEngineStartupCheckRun::new_for_test(Some(pack), &list);
    assert!(matches!(
        retry.check(&list[0], &cancel),
        EngineCheckOutcome::Valid { .. }
    ));
    assert_eq!(retry.root_open_calls(), 1);
}

#[test]
fn shared_root_fd_stays_anchored_after_root_rename_and_new_run_reopens() {
    let list = targets();
    let fixture = Fixture::new("anchor");
    fixture.write_valid_pack(&list);
    let run = LinuxEngineStartupCheckRun::new_for_test(Some(fixture.root.clone()), &list);
    let cancel = nekooffice_engine_pack::CancelFlag::new();
    assert!(matches!(
        run.check(&list[0], &cancel),
        EngineCheckOutcome::Valid { .. }
    ));
    let moved = fixture.root.with_extension("moved");
    let _ = fs::remove_dir_all(&moved);
    fs::rename(&fixture.root, &moved).unwrap();
    fs::create_dir_all(&fixture.root).unwrap();
    fixture.write("share/nekooffice/engine.json", b"{broken");
    assert!(
        matches!(
            run.check(&list[1], &cancel),
            EngineCheckOutcome::Valid { .. }
        ),
        "same run must keep the original root inode"
    );
    assert_eq!(run.root_open_calls(), 1);
    let fresh = LinuxEngineStartupCheckRun::new_for_test(Some(fixture.root.clone()), &list);
    assert!(matches!(
        fresh.check(&list[0], &cancel),
        EngineCheckOutcome::Failed(EngineStartupFailure::ManifestInvalid(_))
    ));
    assert_eq!(fresh.root_open_calls(), 1);
    fs::remove_dir_all(&moved).unwrap();
}

#[test]
fn run_with_scope_maps_cancelled_and_valid_outcomes() {
    let list = targets();
    let fixture = Fixture::new("run-scope");
    fixture.write_valid_pack(&list);
    let scope = LinuxEnginePackScope::open(fixture.root.as_os_str(), &manifests(&list)).unwrap();
    let cancel = nekooffice_engine_pack::CancelFlag::new();
    assert!(matches!(
        run_with_scope(&scope, &list[0], &cancel),
        EngineCheckOutcome::Valid { .. }
    ));
    cancel.cancel();
    assert_eq!(
        run_with_scope(&scope, &list[0], &cancel),
        EngineCheckOutcome::Cancelled
    );
}

#[test]
fn root_error_mapping_covers_every_platform_variant() {
    let engine = EngineId::parse("office").unwrap();
    let cases = [
        (
            LinuxEnginePackOpenError::InvalidRoot,
            EngineRootFailure::InvalidRoot,
        ),
        (
            LinuxEnginePackOpenError::NoManifests,
            EngineRootFailure::NoManifests,
        ),
        (
            LinuxEnginePackOpenError::DuplicateEngine {
                engine: engine.clone(),
            },
            EngineRootFailure::DuplicateEngine,
        ),
        (
            LinuxEnginePackOpenError::RootMissing,
            EngineRootFailure::Missing,
        ),
        (
            LinuxEnginePackOpenError::RootNotDirectory,
            EngineRootFailure::NotDirectory,
        ),
        (
            LinuxEnginePackOpenError::RootUnsafePath,
            EngineRootFailure::UnsafePath,
        ),
        (
            LinuxEnginePackOpenError::RootPermissionDenied,
            EngineRootFailure::PermissionDenied,
        ),
        (
            LinuxEnginePackOpenError::RootUnsupported,
            EngineRootFailure::Unsupported,
        ),
        (
            LinuxEnginePackOpenError::RootUnavailable,
            EngineRootFailure::Unavailable,
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(map_root_error(error), expected);
    }
    assert_eq!(
        super::panel_copy::root_failure_message(EngineRootFailure::UnsafePath),
        MessageId::EngineStatusRootUnsafe
    );
    assert_eq!(
        super::panel_copy::root_failure_message(EngineRootFailure::PermissionDenied),
        MessageId::EngineStatusRootPermission
    );
    assert_eq!(
        super::panel_copy::root_failure_message(EngineRootFailure::Unsupported),
        MessageId::EngineStatusRootUnsupported
    );
}

#[test]
fn pack_outcome_mapping_covers_every_variant() {
    let list = targets();
    let manifest = manifest_for(&list[0]);
    let valid = map_pack_check_outcome(PackCheckOutcome::Valid(manifest));
    match valid {
        EngineCheckOutcome::Valid { version, build_id } => {
            assert_eq!(version.as_str(), "7.0.0-fixture");
            assert_eq!(build_id.as_str(), "fixture-build-7");
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(
        map_pack_check_outcome(PackCheckOutcome::Cancelled),
        EngineCheckOutcome::Cancelled
    );
    assert_eq!(
        map_pack_check_outcome(PackCheckOutcome::DiscoveryMissing),
        EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryMissing)
    );
    assert_eq!(
        map_pack_check_outcome(PackCheckOutcome::DiscoveryUnreadable),
        EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryUnreadable)
    );
    assert_eq!(
        map_pack_check_outcome(PackCheckOutcome::DiscoveryTooLarge { limit: 9 }),
        EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryTooLarge { limit: 9 })
    );
    let manifest_invalid = ManifestDecodeError::Validation(ManifestError::TooLargeEncoding {
        encoded_len: 3,
        limit: 2,
    });
    assert_eq!(
        map_pack_check_outcome(PackCheckOutcome::ManifestInvalid(manifest_invalid.clone())),
        EngineCheckOutcome::Failed(EngineStartupFailure::ManifestInvalid(manifest_invalid))
    );
    let incompatible = nekooffice_engine_pack::Incompatibility::TargetMismatch {
        expected: TargetId::parse("a").unwrap(),
        found: TargetId::parse("b").unwrap(),
    };
    assert_eq!(
        map_pack_check_outcome(PackCheckOutcome::Incompatible(incompatible.clone())),
        EngineCheckOutcome::Failed(EngineStartupFailure::Incompatible(incompatible))
    );
    let resource_failure = ResourceValidationFailure::Missing {
        engine: list[0].engine().clone(),
        resource: ResourceId::parse("r1").unwrap(),
    };
    assert_eq!(
        map_pack_check_outcome(PackCheckOutcome::ResourcesInvalid(resource_failure.clone())),
        EngineCheckOutcome::Failed(EngineStartupFailure::ResourcesInvalid(resource_failure))
    );
}

#[test]
fn real_plan_valid_and_debug_redaction() {
    let list = targets();
    let fixture = Fixture::new("SECRET-ROOT-TOKEN");
    fixture.write_valid_pack(&list);
    let checker = LinuxEngineStartupChecker::from_targets(Some(fixture.root.clone()), &list);
    assert!(!format!("{checker:?}").contains("SECRET-ROOT-TOKEN"));
    let run = LinuxEngineStartupCheckRun::new_for_test(Some(fixture.root.clone()), &list);
    assert!(!format!("{run:?}").contains("SECRET-ROOT-TOKEN"));
    let plan =
        EngineStartupPlan::from_package_root(Some(fixture.root.clone()), list.clone()).unwrap();
    assert!(!format!("{plan:?}").contains("SECRET-ROOT-TOKEN"));
    let run = plan.begin_run();
    let cancel = nekooffice_engine_pack::CancelFlag::new();
    for target in &list {
        assert!(matches!(
            run.check(target, &cancel),
            EngineCheckOutcome::Valid { .. }
        ));
    }
}

#[test]
fn real_root_permission_and_symlink_roots_map_safely() {
    let list = targets();
    let fixture = Fixture::new("root-unsafe");
    let link = fixture.root.with_extension("link");
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(&fixture.root, &link).unwrap();
    let run = LinuxEngineStartupCheckRun::new_for_test(Some(link.clone()), &list);
    let cancel = nekooffice_engine_pack::CancelFlag::new();
    assert_eq!(
        run.check(&list[0], &cancel),
        EngineCheckOutcome::Failed(EngineStartupFailure::Root(EngineRootFailure::UnsafePath))
    );
    let _ = fs::remove_file(&link);
    if fs::metadata(&fixture.root).unwrap().uid() == 0 {
        eprintln!("blocked: running as root cannot observe EACCES");
        return;
    }
    let denied = Fixture::new("root-denied");
    fs::set_permissions(
        &denied.root,
        <fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o000),
    )
    .unwrap();
    let run = LinuxEngineStartupCheckRun::new_for_test(Some(denied.root.clone()), &list);
    assert_eq!(
        run.check(&list[0], &cancel),
        EngineCheckOutcome::Failed(EngineStartupFailure::Root(
            EngineRootFailure::PermissionDenied
        ))
    );
    fs::set_permissions(
        &denied.root,
        <fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700),
    )
    .unwrap();
}

#[test]
fn capability_reasons_cover_every_state_and_ui_mapping_follows_capability() {
    let engine = EngineId::parse("office").unwrap();
    let generation = EngineStartupGeneration::new(1).unwrap();
    let entry = |status: EnginePackStatus| {
        EngineStartupEntry::new(engine.clone(), MessageId::EngineStatusOffice, status)
    };
    let cases = [
        (
            EnginePackStatus::WaitingForDataRoot,
            EngineDisabledReason::WaitingForDataRoot,
            MessageId::EngineStatusWaitingRoot,
        ),
        (
            EnginePackStatus::Checking { generation },
            EngineDisabledReason::Checking,
            MessageId::EngineStatusChecking,
        ),
        (
            EnginePackStatus::Valid {
                generation,
                version: VersionToken::parse("7.0.0-fixture").unwrap(),
                build_id: BuildId::parse("fixture-build-7").unwrap(),
            },
            EngineDisabledReason::HandshakeUnavailable,
            MessageId::EngineStatusPackMatched,
        ),
        (
            EnginePackStatus::Failed {
                generation: Some(generation),
                failure: EngineStartupFailure::DiscoveryMissing,
            },
            EngineDisabledReason::PackInvalid,
            MessageId::EngineStatusMissing,
        ),
        (
            EnginePackStatus::Failed {
                generation: None,
                failure: EngineStartupFailure::Stopped,
            },
            EngineDisabledReason::CheckStopped,
            MessageId::EngineStatusStopped,
        ),
        (
            EnginePackStatus::Cancelled { generation },
            EngineDisabledReason::Cancelled,
            MessageId::EngineStatusCancelled,
        ),
    ];
    for (status, reason, message) in cases {
        let entry = entry(status.clone());
        let expected = EngineCapabilityState::Disabled(reason);
        assert_eq!(entry.capability(), expected, "{status:?}");
        let snapshot = EngineStartupSnapshot::new(Some(generation), true, vec![entry]);
        assert_eq!(snapshot.capability_for(&engine), expected);
        assert_eq!(
            panel_copy::entry_message_id(&snapshot.entries()[0]),
            message
        );
    }
    let valid = entry(EnginePackStatus::Valid {
        generation,
        version: VersionToken::parse("7.0.0-fixture").unwrap(),
        build_id: BuildId::parse("fixture-build-7").unwrap(),
    });
    assert_eq!(
        entry(EnginePackStatus::Failed {
            generation: None,
            failure: EngineStartupFailure::Stopped,
        })
        .capability(),
        EngineCapabilityState::Disabled(EngineDisabledReason::CheckStopped)
    );
    assert_eq!(
        panel_copy::entry_message_id_with_capability(
            &valid,
            EngineCapabilityState::Disabled(EngineDisabledReason::Cancelled),
        ),
        MessageId::EngineStatusCancelled
    );
    let missing = entry(EnginePackStatus::Failed {
        generation: Some(generation),
        failure: EngineStartupFailure::DiscoveryMissing,
    });
    assert_eq!(
        panel_copy::entry_message_id_with_capability(
            &missing,
            EngineCapabilityState::Disabled(EngineDisabledReason::PackInvalid),
        ),
        MessageId::EngineStatusMissing
    );
    assert_eq!(
        panel_copy::entry_message_id_with_capability(
            &missing,
            EngineCapabilityState::Disabled(EngineDisabledReason::CheckStopped),
        ),
        MessageId::EngineStatusStopped
    );
    assert_eq!(
        panel_copy::capability_message_id(
            EngineCapabilityState::Disabled(EngineDisabledReason::Unconfigured),
            &EnginePackStatus::WaitingForDataRoot,
        ),
        MessageId::EngineStatusRootUnavailable
    );
    assert_eq!(
        panel_copy::capability_message_id(
            EngineCapabilityState::Disabled(EngineDisabledReason::Unconfigured),
            &EnginePackStatus::Failed {
                generation: None,
                failure: EngineStartupFailure::DiscoveryMissing,
            },
        ),
        MessageId::EngineStatusMissing
    );
    assert_eq!(
        panel_copy::entry_message_id_with_capability(
            &valid,
            EngineCapabilityState::Disabled(EngineDisabledReason::Unconfigured),
        ),
        MessageId::EngineStatusRootUnavailable
    );
    for (failure, message) in [
        (
            EngineStartupFailure::Root(EngineRootFailure::Unavailable),
            MessageId::EngineStatusRootUnavailable,
        ),
        (
            EngineStartupFailure::Root(EngineRootFailure::UnsafePath),
            MessageId::EngineStatusRootUnsafe,
        ),
        (
            EngineStartupFailure::Root(EngineRootFailure::PermissionDenied),
            MessageId::EngineStatusRootPermission,
        ),
        (
            EngineStartupFailure::ManifestInvalid(ManifestDecodeError::TooLarge {
                actual: 3,
                limit: 2,
            }),
            MessageId::EngineStatusTooLarge,
        ),
    ] {
        let entry = entry(EnginePackStatus::Failed {
            generation: Some(generation),
            failure,
        });
        assert_eq!(
            entry.capability(),
            EngineCapabilityState::Disabled(EngineDisabledReason::PackInvalid)
        );
        assert_eq!(panel_copy::entry_message_id(&entry), message);
    }
}
