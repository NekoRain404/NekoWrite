use std::fs;

use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, CancelFlag, CompatibilityQuery, Incompatibility,
    MAX_MANIFEST_BYTES, PackCheckOutcome, ResourceValidationFailure, TargetId, check_pack,
};
use nekooffice_platform::LinuxEnginePackScope;

use super::support::{Fixture, engine, entry_for, manifest_with, matching_query, rel, sha_digest};

fn scope_for(fixture: &Fixture) -> LinuxEnginePackScope {
    LinuxEnginePackScope::open(
        fixture.root_os(),
        &[(engine("fixture-engine"), rel("engine.json"))],
    )
    .unwrap()
}

struct PackServer {
    fixture: Fixture,
    manifest_bytes: Vec<u8>,
}

impl PackServer {
    fn new(name: &str, resources: Vec<nekooffice_engine_pack::ResourceEntry>) -> Self {
        let fixture = Fixture::new(name);
        let manifest = manifest_with(resources);
        let manifest_bytes = manifest.encode_canonical();
        fixture.write("engine.json", &manifest_bytes);
        Self {
            fixture,
            manifest_bytes,
        }
    }

    fn scope(&self) -> LinuxEnginePackScope {
        scope_for(&self.fixture)
    }
}

fn run(scope: &LinuxEnginePackScope, query: &CompatibilityQuery) -> PackCheckOutcome {
    check_pack(
        scope,
        scope,
        &super::support::discover_request("fixture-engine"),
        query,
        &CancelFlag::new(),
    )
}

#[test]
fn valid_real_pack_passes_and_incompatible_query_is_reported() {
    let worker = b"worker-bytes";
    let config = b"{\"x\":1}";
    let resources = vec![
        entry_for("r1", "bin/worker", worker),
        entry_for("r2", "data/config.json", config),
    ];
    let server = PackServer::new("check-valid", resources);
    server.fixture.write("bin/worker", worker);
    server.fixture.write("data/config.json", config);
    let scope = server.scope();
    let expected = nekooffice_engine_pack::EnginePackManifest::decode(&server.manifest_bytes)
        .expect("manifest decode");
    assert_eq!(
        run(&scope, &matching_query()),
        PackCheckOutcome::Valid(expected)
    );

    let query = CompatibilityQuery::new(
        engine("fixture-engine"),
        TargetId::parse("other-target").unwrap(),
        vec![AbiContract::new(
            AbiId::parse("fixture-abi").unwrap(),
            AbiVersion::new(7).unwrap(),
        )],
        vec![nekooffice_engine_pack::CapabilityId::parse("fixture.capability").unwrap()],
    )
    .unwrap();
    assert_eq!(
        run(&scope, &query),
        PackCheckOutcome::Incompatible(Incompatibility::TargetMismatch {
            expected: TargetId::parse("other-target").unwrap(),
            found: TargetId::parse("fixture-target").unwrap(),
        })
    );
}

#[test]
fn invalid_manifest_bytes_fail_after_discovery() {
    let fixture = Fixture::new("check-invalid-manifest");
    fixture.write("engine.json", b"{ not valid json");
    let scope = scope_for(&fixture);
    assert!(matches!(
        run(&scope, &matching_query()),
        PackCheckOutcome::ManifestInvalid(_)
    ));
}

#[test]
fn discovery_missing_and_unreadable_map_to_discovery_outcomes() {
    let fixture = Fixture::new("check-discovery");
    let scope = scope_for(&fixture);
    assert_eq!(
        run(&scope, &matching_query()),
        PackCheckOutcome::DiscoveryMissing
    );
    fs::create_dir(fixture.path("engine.json")).unwrap();
    assert_eq!(
        run(&scope, &matching_query()),
        PackCheckOutcome::DiscoveryUnreadable
    );
    fs::remove_dir(fixture.path("engine.json")).unwrap();
    let file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(fixture.path("engine.json"))
        .unwrap();
    file.set_len((MAX_MANIFEST_BYTES + 1) as u64).unwrap();
    drop(file);
    assert_eq!(
        run(&scope, &matching_query()),
        PackCheckOutcome::DiscoveryTooLarge {
            limit: MAX_MANIFEST_BYTES
        }
    );
}

#[test]
fn pre_cancelled_check_returns_cancelled_at_entry_gate() {
    let fixture = Fixture::new("check-cancel");
    let scope = scope_for(&fixture);
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(
        check_pack(
            &scope,
            &scope,
            &super::support::discover_request("fixture-engine"),
            &matching_query(),
            &cancel,
        ),
        PackCheckOutcome::Cancelled
    );
}

#[test]
fn resource_missing_is_reported_through_validate_resources() {
    let worker = b"worker";
    let server = PackServer::new(
        "check-missing",
        vec![
            entry_for("r1", "bin/worker", worker),
            entry_for("r2", "bin/missing", b"absent"),
        ],
    );
    server.fixture.write("bin/worker", worker);
    let scope = server.scope();
    assert_eq!(
        run(&scope, &matching_query()),
        PackCheckOutcome::ResourcesInvalid(ResourceValidationFailure::Missing {
            engine: engine("fixture-engine"),
            resource: nekooffice_engine_pack::ResourceId::parse("r2").unwrap(),
        })
    );
}

#[test]
fn resource_size_and_digest_mismatches_report_expected_and_actual() {
    let worker = b"worker";
    let server = PackServer::new("check-size", vec![entry_for("r1", "bin/worker", worker)]);
    server.fixture.write("bin/worker", b"worker-longer");
    let scope = server.scope();
    assert_eq!(
        run(&scope, &matching_query()),
        PackCheckOutcome::ResourcesInvalid(ResourceValidationFailure::SizeMismatch {
            engine: engine("fixture-engine"),
            resource: nekooffice_engine_pack::ResourceId::parse("r1").unwrap(),
            expected: worker.len() as u64,
            actual: b"worker-longer".len() as u64,
        })
    );

    server.fixture.write("bin/worker", b"WORKER");
    assert_eq!(
        run(&scope, &matching_query()),
        PackCheckOutcome::ResourcesInvalid(ResourceValidationFailure::DigestMismatch {
            engine: engine("fixture-engine"),
            resource: nekooffice_engine_pack::ResourceId::parse("r1").unwrap(),
            expected: sha_digest(worker),
            actual: sha_digest(b"WORKER"),
        })
    );
}
