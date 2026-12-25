use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, BuildId, BuildTime, CancelFlag, CapabilityId,
    CompatibilityQuery, DiscoveryOutcome, DiscoveryRequest, EngineId, EnginePackDiscoveryPort,
    EnginePackManifest, EnginePackResourceProbePort, ManifestBytes, ManifestDecodeError,
    ManifestParts, PackCheckOutcome, PackScope, ResourceEntry, ResourceId, ResourceKind,
    ResourcePath, ResourceProbeOutcome, ResourceProbeRequest, ResourceValidationFailure,
    ResourceValidationOutcome, Sha256Digest, SourceCommit, TargetId, VersionToken, check_pack,
    validate_resources,
};

fn hex_digest(byte: u8) -> Sha256Digest {
    Sha256Digest::parse(&format!("{byte:02x}").repeat(32)).unwrap()
}

fn resource(id: &str, path: &str, size: u64) -> ResourceEntry {
    ResourceEntry::new(
        ResourceId::parse(id).unwrap(),
        ResourceKind::Data,
        ResourcePath::parse(path).unwrap(),
        size,
        hex_digest(0xaa),
    )
}

fn base_resources() -> Vec<ResourceEntry> {
    vec![
        resource("r1", "f1", 10),
        resource("r2", "f2", 20),
        resource("r3", "f3", 30),
    ]
}

fn manifest_with(resources: Vec<ResourceEntry>) -> EnginePackManifest {
    EnginePackManifest::new(ManifestParts::new(
        EngineId::parse("fixture-engine").unwrap(),
        VersionToken::parse("7.0.0-fixture").unwrap(),
        BuildId::parse("fixture-build-7").unwrap(),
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

fn manifest() -> EnginePackManifest {
    manifest_with(base_resources())
}

fn matching_query() -> CompatibilityQuery {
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

fn discovery_request() -> DiscoveryRequest {
    DiscoveryRequest::new(EngineId::parse("fixture-engine").unwrap())
}

struct FnDiscovery<F> {
    calls: AtomicUsize,
    f: F,
}

impl<F> FnDiscovery<F>
where
    F: Fn(&DiscoveryRequest, &CancelFlag) -> DiscoveryOutcome + Send + Sync,
{
    fn new(f: F) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            f,
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl<F> EnginePackDiscoveryPort for FnDiscovery<F>
where
    F: Fn(&DiscoveryRequest, &CancelFlag) -> DiscoveryOutcome + Send + Sync,
{
    fn discover(&self, request: &DiscoveryRequest, cancel: &CancelFlag) -> DiscoveryOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        (self.f)(request, cancel)
    }
}

struct FnProbe<F> {
    calls: AtomicUsize,
    f: F,
}

impl<F> FnProbe<F>
where
    F: Fn(&ResourceProbeRequest, &CancelFlag) -> ResourceProbeOutcome + Send + Sync,
{
    fn new(f: F) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            f,
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl<F> EnginePackResourceProbePort for FnProbe<F>
where
    F: Fn(&ResourceProbeRequest, &CancelFlag) -> ResourceProbeOutcome + Send + Sync,
{
    fn probe(&self, request: &ResourceProbeRequest, cancel: &CancelFlag) -> ResourceProbeOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        (self.f)(request, cancel)
    }
}

struct ScriptedProbe {
    calls: AtomicUsize,
    script: Mutex<Vec<ResourceProbeOutcome>>,
}

impl ScriptedProbe {
    fn new(script: Vec<ResourceProbeOutcome>) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            script: Mutex::new(script),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl EnginePackResourceProbePort for ScriptedProbe {
    fn probe(&self, _: &ResourceProbeRequest, _: &CancelFlag) -> ResourceProbeOutcome {
        let index = self.calls.fetch_add(1, Ordering::SeqCst);
        self.script
            .lock()
            .unwrap()
            .get(index)
            .cloned()
            .unwrap_or(ResourceProbeOutcome::Match)
    }
}

struct CancellingProbe {
    calls: AtomicUsize,
    cancel_on: usize,
    outcome: ResourceProbeOutcome,
}

impl CancellingProbe {
    fn new(cancel_on: usize, outcome: ResourceProbeOutcome) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            cancel_on,
            outcome,
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl EnginePackResourceProbePort for CancellingProbe {
    fn probe(&self, _: &ResourceProbeRequest, cancel: &CancelFlag) -> ResourceProbeOutcome {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if call == self.cancel_on {
            cancel.cancel();
        }
        self.outcome.clone()
    }
}

fn run_discovery(
    outcome: DiscoveryOutcome,
    query: &CompatibilityQuery,
) -> (PackCheckOutcome, usize) {
    let discovery = FnDiscovery::new(move |_, _| outcome.clone());
    let probe = ScriptedProbe::new(vec![]);
    let cancel = CancelFlag::new();
    let request = discovery_request();
    let result = check_pack(&discovery, &probe, &request, query, &cancel);
    assert_eq!(discovery.calls(), 1);
    (result, probe.calls())
}

#[test]
fn discovery_outcomes_map_and_failures_skip_probes() {
    let query = matching_query();
    let valid_bytes = manifest().encode_canonical();

    let (result, probes) = run_discovery(
        DiscoveryOutcome::Found(ManifestBytes::new(valid_bytes.clone()).unwrap()),
        &query,
    );
    assert_eq!(result, PackCheckOutcome::Valid(manifest()));
    assert_eq!(probes, 3);

    let (result, probes) = run_discovery(DiscoveryOutcome::Missing, &query);
    assert_eq!(result, PackCheckOutcome::DiscoveryMissing);
    assert_eq!(probes, 0);

    let (result, probes) = run_discovery(DiscoveryOutcome::Unreadable, &query);
    assert_eq!(result, PackCheckOutcome::DiscoveryUnreadable);
    assert_eq!(probes, 0);

    let (result, probes) = run_discovery(DiscoveryOutcome::TooLarge { limit: 777 }, &query);
    assert_eq!(result, PackCheckOutcome::DiscoveryTooLarge { limit: 777 });
    assert_eq!(probes, 0);

    let (result, probes) = run_discovery(DiscoveryOutcome::Cancelled, &query);
    assert_eq!(result, PackCheckOutcome::Cancelled);
    assert_eq!(probes, 0);

    let (result, probes) = run_discovery(
        DiscoveryOutcome::Found(ManifestBytes::new(b"{}".to_vec()).unwrap()),
        &query,
    );
    assert_eq!(
        result,
        PackCheckOutcome::ManifestInvalid(ManifestDecodeError::InvalidJson)
    );
    assert_eq!(probes, 0);

    let incompatible = CompatibilityQuery::new(
        EngineId::parse("other-engine").unwrap(),
        TargetId::parse("fixture-target").unwrap(),
        vec![AbiContract::new(
            AbiId::parse("fixture-abi").unwrap(),
            AbiVersion::new(7).unwrap(),
        )],
        vec![],
    )
    .unwrap();
    let (result, probes) = run_discovery(
        DiscoveryOutcome::Found(ManifestBytes::new(valid_bytes).unwrap()),
        &incompatible,
    );
    assert_eq!(
        result,
        PackCheckOutcome::Incompatible(nekooffice_engine_pack::Incompatibility::EngineMismatch {
            expected: EngineId::parse("other-engine").unwrap(),
            found: EngineId::parse("fixture-engine").unwrap(),
        })
    );
    assert_eq!(probes, 0);
}

#[test]
fn resource_probe_outcomes_map_to_exact_failure_payloads() {
    let manifest = manifest();
    let engine = EngineId::parse("fixture-engine").unwrap();
    let r1 = &manifest.resources()[0];
    let actual_digest = hex_digest(0xbb);
    let cases: Vec<(ResourceProbeOutcome, PackCheckOutcome, usize)> = vec![
        (
            ResourceProbeOutcome::Match,
            PackCheckOutcome::Valid(manifest.clone()),
            3,
        ),
        (
            ResourceProbeOutcome::Missing,
            PackCheckOutcome::ResourcesInvalid(ResourceValidationFailure::Missing {
                engine: engine.clone(),
                resource: r1.id().clone(),
            }),
            1,
        ),
        (
            ResourceProbeOutcome::Unreadable,
            PackCheckOutcome::ResourcesInvalid(ResourceValidationFailure::Unreadable {
                engine: engine.clone(),
                resource: r1.id().clone(),
            }),
            1,
        ),
        (
            ResourceProbeOutcome::Rejected,
            PackCheckOutcome::ResourcesInvalid(ResourceValidationFailure::Rejected {
                engine: engine.clone(),
                resource: r1.id().clone(),
            }),
            1,
        ),
        (
            ResourceProbeOutcome::SizeMismatch { actual: 999 },
            PackCheckOutcome::ResourcesInvalid(ResourceValidationFailure::SizeMismatch {
                engine: engine.clone(),
                resource: r1.id().clone(),
                expected: r1.size(),
                actual: 999,
            }),
            1,
        ),
        (
            ResourceProbeOutcome::DigestMismatch {
                actual: actual_digest,
            },
            PackCheckOutcome::ResourcesInvalid(ResourceValidationFailure::DigestMismatch {
                engine: engine.clone(),
                resource: r1.id().clone(),
                expected: *r1.sha256(),
                actual: actual_digest,
            }),
            1,
        ),
        (
            ResourceProbeOutcome::Cancelled,
            PackCheckOutcome::Cancelled,
            1,
        ),
    ];
    for (probe_outcome, expected, expected_calls) in cases {
        let discovery = FnDiscovery::new({
            let bytes = manifest.encode_canonical();
            move |_, _| DiscoveryOutcome::Found(ManifestBytes::new(bytes.clone()).unwrap())
        });
        let probe = ScriptedProbe::new(vec![probe_outcome]);
        let cancel = CancelFlag::new();
        let result = check_pack(
            &discovery,
            &probe,
            &discovery_request(),
            &matching_query(),
            &cancel,
        );
        assert_eq!(result, expected);
        assert_eq!(probe.calls(), expected_calls);
    }
}

#[test]
fn requests_and_resource_order_are_explicit() {
    let seen_engine = Arc::new(Mutex::new(Vec::new()));
    let seen_resources = Arc::new(Mutex::new(Vec::new()));
    let discovery_seen = seen_engine.clone();
    let discovery = FnDiscovery::new(move |request, _| {
        discovery_seen
            .lock()
            .unwrap()
            .push(request.engine().clone());
        DiscoveryOutcome::Found(ManifestBytes::new(manifest().encode_canonical()).unwrap())
    });
    let probe_seen_engine = seen_engine.clone();
    let probe_seen_resources = seen_resources.clone();
    let probe = FnProbe::new(move |request, _| {
        probe_seen_engine
            .lock()
            .unwrap()
            .push(request.engine().clone());
        probe_seen_resources
            .lock()
            .unwrap()
            .push(request.resource().id().clone());
        ResourceProbeOutcome::Match
    });
    let result = check_pack(
        &discovery,
        &probe,
        &discovery_request(),
        &matching_query(),
        &CancelFlag::new(),
    );
    assert!(matches!(result, PackCheckOutcome::Valid(_)));
    assert_eq!(
        *seen_engine.lock().unwrap(),
        vec![
            EngineId::parse("fixture-engine").unwrap(),
            EngineId::parse("fixture-engine").unwrap(),
            EngineId::parse("fixture-engine").unwrap(),
            EngineId::parse("fixture-engine").unwrap(),
        ]
    );
    assert_eq!(
        *seen_resources.lock().unwrap(),
        vec![
            ResourceId::parse("r1").unwrap(),
            ResourceId::parse("r2").unwrap(),
            ResourceId::parse("r3").unwrap(),
        ]
    );
    let _scope = PackScope::new();
}

#[test]
fn validate_resources_maps_outcomes_and_stops_after_first_failure() {
    let manifest = manifest();
    let engine = EngineId::parse("fixture-engine").unwrap();

    let ok = ScriptedProbe::new(vec![
        ResourceProbeOutcome::Match,
        ResourceProbeOutcome::Match,
        ResourceProbeOutcome::Match,
    ]);
    assert_eq!(
        validate_resources(&manifest, &ok, &CancelFlag::new()),
        ResourceValidationOutcome::Valid
    );
    assert_eq!(ok.calls(), 3);

    let failing = ScriptedProbe::new(vec![
        ResourceProbeOutcome::Match,
        ResourceProbeOutcome::Unreadable,
    ]);
    assert_eq!(
        validate_resources(&manifest, &failing, &CancelFlag::new()),
        ResourceValidationOutcome::Invalid(ResourceValidationFailure::Unreadable {
            engine: engine.clone(),
            resource: ResourceId::parse("r2").unwrap(),
        })
    );
    assert_eq!(failing.calls(), 2);

    let cancelled = ScriptedProbe::new(vec![ResourceProbeOutcome::Cancelled]);
    assert_eq!(
        validate_resources(&manifest, &cancelled, &CancelFlag::new()),
        ResourceValidationOutcome::Cancelled
    );
    assert_eq!(cancelled.calls(), 1);

    let probe = ScriptedProbe::new(vec![]);
    let pre_cancelled = CancelFlag::new();
    pre_cancelled.cancel();
    assert_eq!(
        validate_resources(&manifest, &probe, &pre_cancelled),
        ResourceValidationOutcome::Cancelled
    );
    assert_eq!(probe.calls(), 0);
}

#[test]
fn validate_resources_cancellation_has_priority_and_is_observed_after_each_probe() {
    let manifest = manifest();
    let cancel = CancelFlag::new();
    let probe = CancellingProbe::new(1, ResourceProbeOutcome::Missing);
    assert_eq!(
        validate_resources(&manifest, &probe, &cancel),
        ResourceValidationOutcome::Cancelled
    );
    assert_eq!(probe.calls(), 1);

    let cancel = CancelFlag::new();
    let probe = CancellingProbe::new(1, ResourceProbeOutcome::Match);
    assert_eq!(
        validate_resources(&manifest, &probe, &cancel),
        ResourceValidationOutcome::Cancelled
    );
    assert_eq!(probe.calls(), 1);

    let cancel = CancelFlag::new();
    let probe = CancellingProbe::new(3, ResourceProbeOutcome::Match);
    assert_eq!(
        validate_resources(&manifest, &probe, &cancel),
        ResourceValidationOutcome::Cancelled
    );
    assert_eq!(probe.calls(), 3);

    let single = manifest_with(vec![resource("r1", "f1", 10)]);
    let cancel = CancelFlag::new();
    let probe = CancellingProbe::new(1, ResourceProbeOutcome::Match);
    assert_eq!(
        validate_resources(&single, &probe, &cancel),
        ResourceValidationOutcome::Cancelled
    );
    assert_eq!(probe.calls(), 1);
}

#[test]
fn check_pack_cancellation_gates_cover_every_stage() {
    let query = matching_query();
    let valid_bytes = manifest().encode_canonical();

    let cancel = CancelFlag::new();
    cancel.cancel();
    let discovery = FnDiscovery::new({
        let bytes = valid_bytes.clone();
        move |_, _| DiscoveryOutcome::Found(ManifestBytes::new(bytes.clone()).unwrap())
    });
    let probe = ScriptedProbe::new(vec![]);
    assert_eq!(
        check_pack(&discovery, &probe, &discovery_request(), &query, &cancel),
        PackCheckOutcome::Cancelled
    );
    assert_eq!(discovery.calls(), 0);
    assert_eq!(probe.calls(), 0);

    let cancel = CancelFlag::new();
    let discovery = FnDiscovery::new({
        let cancel = cancel.clone();
        move |_, _| {
            cancel.cancel();
            DiscoveryOutcome::Missing
        }
    });
    let probe = ScriptedProbe::new(vec![]);
    assert_eq!(
        check_pack(&discovery, &probe, &discovery_request(), &query, &cancel),
        PackCheckOutcome::Cancelled
    );
    assert_eq!(discovery.calls(), 1);
    assert_eq!(probe.calls(), 0);

    let cancel = CancelFlag::new();
    let discovery = FnDiscovery::new({
        let cancel = cancel.clone();
        let bytes = valid_bytes.clone();
        move |_, _| {
            cancel.cancel();
            DiscoveryOutcome::Found(ManifestBytes::new(bytes.clone()).unwrap())
        }
    });
    let probe = ScriptedProbe::new(vec![]);
    assert_eq!(
        check_pack(&discovery, &probe, &discovery_request(), &query, &cancel),
        PackCheckOutcome::Cancelled
    );
    assert_eq!(probe.calls(), 0);

    let cancel = CancelFlag::new();
    let discovery = FnDiscovery::new({
        let bytes = valid_bytes.clone();
        move |_, _| DiscoveryOutcome::Found(ManifestBytes::new(bytes.clone()).unwrap())
    });
    let probe = CancellingProbe::new(1, ResourceProbeOutcome::Missing);
    assert_eq!(
        check_pack(&discovery, &probe, &discovery_request(), &query, &cancel),
        PackCheckOutcome::Cancelled
    );
    assert_eq!(probe.calls(), 1);

    let cancel = CancelFlag::new();
    let discovery = FnDiscovery::new({
        let bytes = valid_bytes.clone();
        move |_, _| DiscoveryOutcome::Found(ManifestBytes::new(bytes.clone()).unwrap())
    });
    let probe = CancellingProbe::new(3, ResourceProbeOutcome::Match);
    assert_eq!(
        check_pack(&discovery, &probe, &discovery_request(), &query, &cancel),
        PackCheckOutcome::Cancelled
    );
    assert_eq!(probe.calls(), 3);

    let cancel = CancelFlag::new();
    let discovery = FnDiscovery::new({
        let bytes = valid_bytes;
        move |_, _| DiscoveryOutcome::Found(ManifestBytes::new(bytes.clone()).unwrap())
    });
    let probe = ScriptedProbe::new(vec![]);
    let result = check_pack(&discovery, &probe, &discovery_request(), &query, &cancel);
    assert_eq!(result, PackCheckOutcome::Valid(manifest()));
    cancel.cancel();
    assert_eq!(result, PackCheckOutcome::Valid(manifest()));
}

fn blocking_probe_case(manifest: EnginePackManifest, expected_calls: usize) {
    let started = Arc::new((Mutex::new(false), Condvar::new()));
    let release = Arc::new((Mutex::new(false), Condvar::new()));

    let probe_started = started.clone();
    let probe_release = release.clone();
    let probe = Arc::new(FnProbe::new(move |_, _| {
        *probe_started.0.lock().unwrap() = true;
        probe_started.1.notify_all();
        let mut released = probe_release.0.lock().unwrap();
        while !*released {
            released = probe_release.1.wait(released).unwrap();
        }
        ResourceProbeOutcome::Match
    }));

    let bytes = manifest.encode_canonical();
    let discovery = FnDiscovery::new(move |_, _| {
        DiscoveryOutcome::Found(ManifestBytes::new(bytes.clone()).unwrap())
    });
    let cancel = CancelFlag::new();
    let thread_cancel = cancel.clone();
    let thread_probe = probe.clone();
    let thread = std::thread::spawn(move || {
        check_pack(
            &discovery,
            &*thread_probe,
            &discovery_request(),
            &matching_query(),
            &thread_cancel,
        )
    });

    let mut is_started = started.0.lock().unwrap();
    while !*is_started {
        is_started = started.1.wait(is_started).unwrap();
    }
    drop(is_started);

    cancel.cancel();
    *release.0.lock().unwrap() = true;
    release.1.notify_all();

    let result = thread.join().expect("check_pack thread joins");
    assert_eq!(result, PackCheckOutcome::Cancelled);
    assert_eq!(probe.calls(), expected_calls);
}

#[test]
fn blocking_probe_is_cancelled_across_threads_without_extra_probes() {
    blocking_probe_case(manifest(), 1);
}

#[test]
fn blocking_only_probe_is_cancelled_across_threads_without_extra_probes() {
    blocking_probe_case(manifest_with(vec![resource("r1", "f1", 10)]), 1);
}

#[test]
fn outcome_displays_are_deterministic_and_contain_payloads() {
    let failure = ResourceValidationFailure::SizeMismatch {
        engine: EngineId::parse("fixture-engine").unwrap(),
        resource: ResourceId::parse("r1").unwrap(),
        expected: 10,
        actual: 11,
    };
    let text = failure.to_string();
    assert!(text.contains("fixture-engine") && text.contains("r1"));
    assert!(text.contains("10") && text.contains("11"));
    assert_eq!(text, failure.to_string());
    assert!(
        ResourceValidationOutcome::Invalid(failure.clone())
            .to_string()
            .contains("r1")
    );
    assert!(!DiscoveryOutcome::Cancelled.to_string().is_empty());
    assert!(!ResourceProbeOutcome::Match.to_string().is_empty());
    assert!(!PackCheckOutcome::Valid(manifest()).to_string().is_empty());
    let missing = PackCheckOutcome::DiscoveryMissing.to_string();
    assert_eq!(missing, "manifest discovery missing");
}
