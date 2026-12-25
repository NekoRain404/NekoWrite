use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};

use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, BuildId, BuildTime, CancelFlag, CapabilityId,
    CompatibilityQuery, DiscoveryOutcome, DiscoveryRequest, EngineId, EnginePackDiscoveryPort,
    EnginePackManifest, EnginePackResourceProbePort, ManifestBytes, ManifestParts,
    PackCheckOutcome, ResourceEntry, ResourceId, ResourceKind, ResourcePath, ResourceProbeOutcome,
    ResourceProbeRequest, ResourceValidationFailure, Sha256Digest, SourceCommit, TargetId,
    VersionToken, check_pack,
};

fn digest() -> Sha256Digest {
    Sha256Digest::parse(&"ab".repeat(32)).unwrap()
}

fn resource(id: &str, path: &str, size: u64) -> ResourceEntry {
    ResourceEntry::new(
        ResourceId::parse(id).unwrap(),
        ResourceKind::Data,
        ResourcePath::parse(path).unwrap(),
        size,
        digest(),
    )
}

fn manifest(build: &str, prefix: &str) -> EnginePackManifest {
    let resources = (1..=3)
        .map(|i| resource(&format!("{prefix}{i}"), &format!("{prefix}/f{i}"), i * 10))
        .collect();
    EnginePackManifest::new(ManifestParts::new(
        EngineId::parse("fixture-engine").unwrap(),
        VersionToken::parse("7.0.0-fixture").unwrap(),
        BuildId::parse(build).unwrap(),
        SourceCommit::parse("0123456789abcdef0123456789abcdef01234567").unwrap(),
        BuildTime::parse("2026-01-02T03:04:05Z").unwrap(),
        vec![],
        TargetId::parse("fixture-target").unwrap(),
        vec![AbiContract::new(
            AbiId::parse("fixture-abi").unwrap(),
            AbiVersion::new(7).unwrap(),
        )],
        vec![CapabilityId::parse("fixture.capability").unwrap()],
        resources,
    ))
    .unwrap()
}

fn query() -> CompatibilityQuery {
    CompatibilityQuery::new(
        EngineId::parse("fixture-engine").unwrap(),
        TargetId::parse("fixture-target").unwrap(),
        vec![AbiContract::new(
            AbiId::parse("fixture-abi").unwrap(),
            AbiVersion::new(7).unwrap(),
        )],
        vec![CapabilityId::parse("fixture.capability").unwrap()],
    )
    .unwrap()
}

fn request() -> DiscoveryRequest {
    DiscoveryRequest::new(EngineId::parse("fixture-engine").unwrap())
}

struct ScopeDiscovery {
    calls: AtomicUsize,
    bytes: Vec<u8>,
    start: Arc<Barrier>,
}

impl ScopeDiscovery {
    fn new(manifest: &EnginePackManifest, start: Arc<Barrier>) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            bytes: manifest.encode_canonical(),
            start,
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl EnginePackDiscoveryPort for ScopeDiscovery {
    fn discover(&self, _: &DiscoveryRequest, _: &CancelFlag) -> DiscoveryOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.start.wait();
        DiscoveryOutcome::Found(ManifestBytes::new(self.bytes.clone()).unwrap())
    }
}

struct ScopeProbe {
    calls: AtomicUsize,
    order: Mutex<Vec<String>>,
    fail_on_call: Option<usize>,
    failure: ResourceProbeOutcome,
}

impl ScopeProbe {
    fn new(fail_on_call: Option<usize>, failure: ResourceProbeOutcome) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            order: Mutex::new(Vec::new()),
            fail_on_call,
            failure,
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn order(&self) -> Vec<String> {
        self.order.lock().unwrap().clone()
    }
}

impl EnginePackResourceProbePort for ScopeProbe {
    fn probe(&self, request: &ResourceProbeRequest, _: &CancelFlag) -> ResourceProbeOutcome {
        let index = self.calls.fetch_add(1, Ordering::SeqCst);
        self.order
            .lock()
            .unwrap()
            .push(request.resource().id().to_string());
        if self.fail_on_call == Some(index) {
            self.failure.clone()
        } else {
            ResourceProbeOutcome::Match
        }
    }
}

#[test]
fn independent_scopes_run_concurrently_without_cross_talk() {
    for _round in 0..6 {
        let bundled_manifest = manifest("fixture-build-7", "b");
        let staged_manifest = manifest("fixture-build-8", "s");
        let barrier = Arc::new(Barrier::new(2));
        let bundled_discovery = ScopeDiscovery::new(&bundled_manifest, barrier.clone());
        let staged_discovery = ScopeDiscovery::new(&staged_manifest, barrier.clone());
        let bundled_probe = ScopeProbe::new(None, ResourceProbeOutcome::Match);
        let staged_probe = ScopeProbe::new(Some(1), ResourceProbeOutcome::Rejected);

        let bundled = std::thread::scope(|scope| {
            let bundled_thread = scope.spawn(|| {
                check_pack(
                    &bundled_discovery,
                    &bundled_probe,
                    &request(),
                    &query(),
                    &CancelFlag::new(),
                )
            });
            let staged_result = check_pack(
                &staged_discovery,
                &staged_probe,
                &request(),
                &query(),
                &CancelFlag::new(),
            );
            let bundled_result = bundled_thread.join().expect("bundled thread joins");
            (bundled_result, staged_result)
        });

        assert_eq!(bundled.0, PackCheckOutcome::Valid(bundled_manifest.clone()));
        assert_eq!(
            bundled.1,
            PackCheckOutcome::ResourcesInvalid(ResourceValidationFailure::Rejected {
                engine: EngineId::parse("fixture-engine").unwrap(),
                resource: ResourceId::parse("s2").unwrap(),
            })
        );
        assert_eq!(bundled_discovery.calls(), 1);
        assert_eq!(staged_discovery.calls(), 1);
        assert_eq!(bundled_probe.calls(), 3);
        assert_eq!(staged_probe.calls(), 2);
        assert_eq!(bundled_probe.order(), vec!["b1", "b2", "b3"]);
        assert_eq!(staged_probe.order(), vec!["s1", "s2"]);
        assert_ne!(bundled_manifest.build_id(), staged_manifest.build_id());
        assert_eq!(bundled_manifest.build_id().as_str(), "fixture-build-7");
        assert_eq!(staged_manifest.build_id().as_str(), "fixture-build-8");
    }
}

#[test]
fn repeated_concurrent_scopes_keep_deterministic_results_and_order() {
    let expected_bundled = manifest("fixture-build-7", "b");
    let expected_staged = manifest("fixture-build-8", "s");
    let expected_failure = ResourceValidationFailure::Unreadable {
        engine: EngineId::parse("fixture-engine").unwrap(),
        resource: ResourceId::parse("s1").unwrap(),
    };
    for _round in 0..4 {
        let barrier = Arc::new(Barrier::new(2));
        let bundled_discovery = ScopeDiscovery::new(&expected_bundled, barrier.clone());
        let staged_discovery = ScopeDiscovery::new(&expected_staged, barrier.clone());
        let bundled_probe = ScopeProbe::new(None, ResourceProbeOutcome::Match);
        let staged_probe = ScopeProbe::new(Some(0), ResourceProbeOutcome::Unreadable);

        let (bundled_result, staged_result) = std::thread::scope(|scope| {
            let staged = scope.spawn(|| {
                check_pack(
                    &staged_discovery,
                    &staged_probe,
                    &request(),
                    &query(),
                    &CancelFlag::new(),
                )
            });
            let bundled_result = check_pack(
                &bundled_discovery,
                &bundled_probe,
                &request(),
                &query(),
                &CancelFlag::new(),
            );
            (bundled_result, staged.join().expect("staged thread joins"))
        });

        assert_eq!(
            bundled_result,
            PackCheckOutcome::Valid(expected_bundled.clone())
        );
        assert_eq!(
            staged_result,
            PackCheckOutcome::ResourcesInvalid(expected_failure.clone())
        );
        assert_eq!(bundled_probe.calls(), 3);
        assert_eq!(staged_probe.calls(), 1);
        assert_eq!(bundled_probe.order(), vec!["b1", "b2", "b3"]);
        assert_eq!(staged_probe.order(), vec!["s1"]);
    }
}
