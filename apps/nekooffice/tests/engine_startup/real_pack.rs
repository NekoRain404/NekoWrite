use super::support::*;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use nekooffice_app::engine_startup::{
    EngineCheckOutcome, EngineRootFailure, EngineStartupFailure, EngineStartupPlan,
    EngineStartupTarget,
};
use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, BuildId, BuildTime, EnginePackManifest, ManifestDecodeError,
    ManifestParts, ResourceEntry, ResourceId, ResourceKind, ResourcePath, Sha256Digest,
    SourceCommit, TargetId, VersionToken,
};

const OTHER_DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const WORKER_BYTES: &[u8] = b"engine-startup-fixture-worker";
const WORKER_DIGEST: &str = "abbe9b38a5d5967f1045af7ed0a24a323266e8b47c59519909588a67a0c9b5ec";

fn write_file(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("parent");
    }
    fs::write(path, bytes).expect("write fixture");
}

fn write_valid_pack(root: &Path, targets: &[EngineStartupTarget]) {
    write_file(root, "bin/worker", WORKER_BYTES);
    for target in targets {
        write_manifest(root, target, &manifest_for(target));
    }
}

fn manifest_for(target: &EngineStartupTarget) -> EnginePackManifest {
    manifest_with(
        target,
        target.query().target().clone(),
        target.query().abi().to_vec(),
        vec![valid_resource("r1", "bin/worker")],
    )
}

fn manifest_with(
    target: &EngineStartupTarget,
    target_id: TargetId,
    abi: Vec<AbiContract>,
    resources: Vec<ResourceEntry>,
) -> EnginePackManifest {
    EnginePackManifest::new(ManifestParts::new(
        target.engine().clone(),
        VersionToken::parse("7.0.0-fixture").unwrap(),
        BuildId::parse("fixture-build-7").unwrap(),
        SourceCommit::parse("0123456789abcdef0123456789abcdef01234567").unwrap(),
        BuildTime::parse("2026-01-02T03:04:05Z").unwrap(),
        vec![],
        target_id,
        abi,
        vec![],
        resources,
    ))
    .unwrap()
}

fn valid_resource(id: &str, path: &str) -> ResourceEntry {
    ResourceEntry::new(
        ResourceId::parse(id).unwrap(),
        ResourceKind::Data,
        ResourcePath::parse(path).unwrap(),
        WORKER_BYTES.len() as u64,
        Sha256Digest::parse(WORKER_DIGEST).unwrap(),
    )
}

fn write_manifest(root: &Path, target: &EngineStartupTarget, manifest: &EnginePackManifest) {
    write_file(
        root,
        target.manifest().as_str(),
        &manifest.encode_canonical(),
    );
}

fn run_check(plan: &EngineStartupPlan, target: &EngineStartupTarget) -> EngineCheckOutcome {
    plan.begin_run()
        .check(target, &nekooffice_engine_pack::CancelFlag::new())
}

fn assert_manifest_invalid(
    outcome: EngineCheckOutcome,
    expected: fn(&ManifestDecodeError) -> bool,
) {
    match outcome {
        EngineCheckOutcome::Failed(EngineStartupFailure::ManifestInvalid(error)) => {
            assert!(expected(&error), "unexpected manifest error {error:?}");
        }
        other => panic!("expected ManifestInvalid, got {other:?}"),
    }
}

#[test]
fn valid_pack_matches_both_engines_and_debug_redacts_root() {
    let fixture = TempBase::new("SECRET-ROOT-TOKEN");
    let targets = targets();
    write_valid_pack(&fixture.path, &targets);
    let plan =
        EngineStartupPlan::from_package_root(Some(fixture.path.clone()), targets.clone()).unwrap();
    assert!(!format!("{plan:?}").contains("SECRET-ROOT-TOKEN"));
    for target in &targets {
        match run_check(&plan, target) {
            EngineCheckOutcome::Valid { version, build_id } => {
                assert_eq!(version.as_str(), "7.0.0-fixture");
                assert_eq!(build_id.as_str(), "fixture-build-7");
            }
            other => panic!("expected Valid, got {other:?}"),
        }
    }
    assert_eq!(
        fs::read(fixture.path.join("bin/worker")).unwrap(),
        WORKER_BYTES
    );
}

#[test]
fn missing_corrupt_and_unsupported_manifests_are_reported() {
    let fixture = TempBase::new("manifest-errors");
    let targets = targets();
    let plan =
        EngineStartupPlan::from_package_root(Some(fixture.path.clone()), targets.clone()).unwrap();
    assert_eq!(
        run_check(&plan, &targets[0]),
        EngineCheckOutcome::Failed(EngineStartupFailure::DiscoveryMissing)
    );

    write_file(&fixture.path, targets[0].manifest().as_str(), b"{broken");
    assert_manifest_invalid(run_check(&plan, &targets[0]), |e| {
        matches!(e, ManifestDecodeError::InvalidJson)
    });

    write_file(
        &fixture.path,
        targets[0].manifest().as_str(),
        br#"{"schema_version":2}"#,
    );
    assert_manifest_invalid(run_check(&plan, &targets[0]), |e| {
        matches!(e, ManifestDecodeError::UnsupportedSchema { found: 2 })
    });
}

#[test]
fn incompatible_target_abi_and_resource_failures_are_reported() {
    let fixture = TempBase::new("mismatch");
    let targets = targets();
    let target = &targets[0];
    write_file(&fixture.path, "bin/worker", WORKER_BYTES);
    let plan =
        EngineStartupPlan::from_package_root(Some(fixture.path.clone()), targets.clone()).unwrap();

    let wrong_target = manifest_with(
        target,
        TargetId::parse("other-target").unwrap(),
        target.query().abi().to_vec(),
        vec![valid_resource("r1", "bin/worker")],
    );
    write_manifest(&fixture.path, target, &wrong_target);
    match run_check(&plan, target) {
        EngineCheckOutcome::Failed(EngineStartupFailure::Incompatible(
            nekooffice_engine_pack::Incompatibility::TargetMismatch { .. },
        )) => {}
        other => panic!("expected target mismatch, got {other:?}"),
    }

    let wrong_abi = manifest_with(
        target,
        target.query().target().clone(),
        vec![AbiContract::new(
            AbiId::parse("office-abi").unwrap(),
            AbiVersion::new(2).unwrap(),
        )],
        vec![valid_resource("r1", "bin/worker")],
    );
    write_manifest(&fixture.path, target, &wrong_abi);
    match run_check(&plan, target) {
        EngineCheckOutcome::Failed(EngineStartupFailure::Incompatible(
            nekooffice_engine_pack::Incompatibility::AbiVersionMismatch { .. },
        )) => {}
        other => panic!("expected ABI mismatch, got {other:?}"),
    }

    let missing_resource = manifest_with(
        target,
        target.query().target().clone(),
        target.query().abi().to_vec(),
        vec![valid_resource("r1", "bin/missing")],
    );
    write_manifest(&fixture.path, target, &missing_resource);
    match run_check(&plan, target) {
        EngineCheckOutcome::Failed(EngineStartupFailure::ResourcesInvalid(
            nekooffice_engine_pack::ResourceValidationFailure::Missing { .. },
        )) => {}
        other => panic!("expected resource missing, got {other:?}"),
    }

    let size_mismatch = manifest_with(
        target,
        target.query().target().clone(),
        target.query().abi().to_vec(),
        vec![ResourceEntry::new(
            ResourceId::parse("r1").unwrap(),
            ResourceKind::Data,
            ResourcePath::parse("bin/worker").unwrap(),
            WORKER_BYTES.len() as u64 + 1,
            Sha256Digest::parse(OTHER_DIGEST).unwrap(),
        )],
    );
    write_manifest(&fixture.path, target, &size_mismatch);
    match run_check(&plan, target) {
        EngineCheckOutcome::Failed(EngineStartupFailure::ResourcesInvalid(
            nekooffice_engine_pack::ResourceValidationFailure::SizeMismatch { actual, .. },
        )) => assert_eq!(actual, WORKER_BYTES.len() as u64),
        other => panic!("expected size mismatch, got {other:?}"),
    }

    let wrong_digest = manifest_with(
        target,
        target.query().target().clone(),
        target.query().abi().to_vec(),
        vec![ResourceEntry::new(
            ResourceId::parse("r1").unwrap(),
            ResourceKind::Data,
            ResourcePath::parse("bin/worker").unwrap(),
            WORKER_BYTES.len() as u64,
            Sha256Digest::parse(OTHER_DIGEST).unwrap(),
        )],
    );
    write_manifest(&fixture.path, target, &wrong_digest);
    match run_check(&plan, target) {
        EngineCheckOutcome::Failed(EngineStartupFailure::ResourcesInvalid(
            nekooffice_engine_pack::ResourceValidationFailure::DigestMismatch { .. },
        )) => {}
        other => panic!("expected digest mismatch, got {other:?}"),
    }

    write_valid_pack(&fixture.path, &targets);
    let victim = fixture.path.join("victim");
    fs::write(&victim, WORKER_BYTES).unwrap();
    fs::remove_file(fixture.path.join("bin/worker")).unwrap();
    symlink(&victim, fixture.path.join("bin/worker")).unwrap();
    match run_check(&plan, target) {
        EngineCheckOutcome::Failed(EngineStartupFailure::ResourcesInvalid(
            nekooffice_engine_pack::ResourceValidationFailure::Rejected { .. },
        )) => {}
        other => panic!("expected resource rejected, got {other:?}"),
    }
}

#[test]
fn root_shapes_and_none_root_map_safely() {
    let fixture = TempBase::new("roots");
    let targets = targets();
    let missing = fixture.path.join("missing");
    let plan = EngineStartupPlan::from_package_root(Some(missing), targets.clone()).unwrap();
    assert_eq!(
        run_check(&plan, &targets[0]),
        EngineCheckOutcome::Failed(EngineStartupFailure::Root(EngineRootFailure::Missing))
    );

    let link = fixture.path.join("root-link");
    let real = fixture.path.join("real");
    fs::create_dir_all(&real).unwrap();
    symlink(&real, &link).unwrap();
    let plan = EngineStartupPlan::from_package_root(Some(link), targets.clone()).unwrap();
    assert_eq!(
        run_check(&plan, &targets[0]),
        EngineCheckOutcome::Failed(EngineStartupFailure::Root(EngineRootFailure::UnsafePath))
    );

    let plan = EngineStartupPlan::from_package_root(None, targets).unwrap();
    for target in plan.targets() {
        assert_eq!(
            run_check(&plan, target),
            EngineCheckOutcome::Failed(EngineStartupFailure::Root(EngineRootFailure::Unavailable))
        );
    }
}

#[test]
fn same_run_anchors_old_root_and_new_plan_reopens() {
    let fixture = TempBase::new("anchor");
    let targets = targets();
    write_valid_pack(&fixture.path, &targets);
    let plan =
        EngineStartupPlan::from_package_root(Some(fixture.path.clone()), targets.clone()).unwrap();
    let run = plan.begin_run();
    let cancel = nekooffice_engine_pack::CancelFlag::new();
    assert!(matches!(
        run.check(&targets[0], &cancel),
        EngineCheckOutcome::Valid { .. }
    ));
    let moved = fixture.path.with_extension("moved");
    let _ = fs::remove_dir_all(&moved);
    fs::rename(&fixture.path, &moved).unwrap();
    fs::create_dir_all(&fixture.path).unwrap();
    write_file(&fixture.path, targets[0].manifest().as_str(), b"{broken");
    assert!(matches!(
        run.check(&targets[1], &cancel),
        EngineCheckOutcome::Valid { .. }
    ));
    let fresh = EngineStartupPlan::from_package_root(Some(fixture.path.clone()), targets).unwrap();
    assert_manifest_invalid(run_check(&fresh, &fresh.targets()[0]), |e| {
        matches!(e, ManifestDecodeError::InvalidJson)
    });
    fs::remove_dir_all(&moved).unwrap();
}
