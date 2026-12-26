//! Unit tests for the Linux engine-pack adapter seam, errno tables and
//! deterministic cancellation/fault boundaries.

use std::fs::{self, OpenOptions};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, BuildId, BuildTime, CancelFlag, CapabilityId,
    CompatibilityQuery, DiscoveryOutcome, DiscoveryRequest, EngineId, EnginePackDiscoveryPort,
    EnginePackManifest, EnginePackResourceProbePort, MAX_MANIFEST_BYTES, ManifestParts,
    PackCheckOutcome, ResourceEntry, ResourceId, ResourceKind, ResourcePath, ResourceProbeOutcome,
    ResourceProbeRequest, Sha256Digest, SourceCommit, TargetId, VersionToken, check_pack,
};
use rustix::fs::{Mode, OFlags};
use rustix::io::Errno;
use sha2::{Digest, Sha256};

use super::test_seam::{
    SeamGuard, hits, inject_action, inject_action_nth, inject_delay, inject_errno, reset,
};
use super::{LinuxEnginePackOpenError, LinuxEnginePackScope, Point, discovery, open, resource};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let base = std::env::var_os("CARGO_TARGET_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = base.join(format!(
            "nko-engine-unit-{name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        Self { root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.path(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    fn root_fd(&self) -> OwnedFd {
        rustix::fs::open(
            &self.root,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.root, fs::Permissions::from_mode(0o700));
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn engine_id() -> EngineId {
    EngineId::parse("fixture-engine").unwrap()
}

fn rel(path: &str) -> ResourcePath {
    ResourcePath::parse(path).unwrap()
}

fn mappings() -> Vec<(EngineId, ResourcePath)> {
    vec![(engine_id(), rel("engine.json"))]
}

fn scope_for(fixture: &Fixture) -> LinuxEnginePackScope {
    LinuxEnginePackScope::open(fixture.root.as_os_str(), &mappings()).unwrap()
}

fn digest(bytes: &[u8]) -> Sha256Digest {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let value: [u8; 32] = hasher.finalize().into();
    Sha256Digest::from_bytes(value)
}

fn entry_with(path: &str, size: u64, sha: Sha256Digest) -> ResourceEntry {
    ResourceEntry::new(
        ResourceId::parse("r1").unwrap(),
        ResourceKind::Data,
        rel(path),
        size,
        sha,
    )
}

fn entry(path: &str, bytes: &[u8]) -> ResourceEntry {
    entry_with(path, bytes.len() as u64, digest(bytes))
}

fn discover(scope: &LinuxEnginePackScope) -> DiscoveryOutcome {
    scope.discover(&DiscoveryRequest::new(engine_id()), &CancelFlag::new())
}

fn probe(scope: &LinuxEnginePackScope, entry: ResourceEntry) -> ResourceProbeOutcome {
    scope.probe(
        &ResourceProbeRequest::new(engine_id(), entry),
        &CancelFlag::new(),
    )
}

fn cancel_at(point: Point, cancel: &CancelFlag) -> SeamGuard {
    let cancel = cancel.clone();
    inject_action(point, move || cancel.cancel())
}

fn fixture_manifest(resources: Vec<ResourceEntry>) -> EnginePackManifest {
    EnginePackManifest::new(ManifestParts::new(
        engine_id(),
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

fn matching_query() -> CompatibilityQuery {
    CompatibilityQuery::new(
        engine_id(),
        TargetId::parse("fixture-target").unwrap(),
        vec![AbiContract::new(
            AbiId::parse("fixture-abi").unwrap(),
            AbiVersion::new(7).unwrap(),
        )],
        vec![CapabilityId::parse("fixture.capability").unwrap()],
    )
    .unwrap()
}

fn append(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    std::io::Write::write_all(&mut file, bytes).unwrap();
}

fn truncate(path: &Path, len: u64) {
    OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(len)
        .unwrap();
}

fn replace(path: &Path, bytes: &[u8]) {
    fs::remove_file(path).unwrap();
    fs::write(path, bytes).unwrap();
}

#[derive(Clone, Copy, Debug)]
enum Mutation {
    Append(&'static [u8]),
    Truncate(u64),
    Replace(&'static [u8]),
    Delete,
    Symlink,
}

fn apply(mutation: Mutation, path: &Path, victim: &Path) {
    match mutation {
        Mutation::Append(bytes) => append(path, bytes),
        Mutation::Truncate(len) => truncate(path, len),
        Mutation::Replace(bytes) => replace(path, bytes),
        Mutation::Delete => fs::remove_file(path).unwrap(),
        Mutation::Symlink => {
            fs::remove_file(path).unwrap();
            symlink(victim, path).unwrap();
        }
    }
}

#[test]
fn frozen_errno_mapping_tables_cover_documented_cases() {
    use LinuxEnginePackOpenError as E;
    for (errno, expected) in [
        (Errno::NOENT, E::RootMissing),
        (Errno::NOTDIR, E::RootNotDirectory),
        (Errno::LOOP, E::RootUnsafePath),
        (Errno::ACCESS, E::RootPermissionDenied),
        (Errno::PERM, E::RootPermissionDenied),
        (Errno::NOSYS, E::RootUnsupported),
        (Errno::INVAL, E::RootUnsupported),
        (Errno::OPNOTSUPP, E::RootUnsupported),
        (Errno::IO, E::RootUnavailable),
        (Errno::NOMEM, E::RootUnavailable),
    ] {
        assert_eq!(open::map_root_open(errno), expected, "{errno:?}");
    }
    for (errno, expected) in [
        (Errno::NOENT, DiscoveryOutcome::Missing),
        (Errno::NOTDIR, DiscoveryOutcome::Missing),
        (Errno::LOOP, DiscoveryOutcome::Unreadable),
        (Errno::ACCESS, DiscoveryOutcome::Unreadable),
        (Errno::PERM, DiscoveryOutcome::Unreadable),
        (Errno::IO, DiscoveryOutcome::Unreadable),
        (Errno::NOSYS, DiscoveryOutcome::Unreadable),
        (Errno::INVAL, DiscoveryOutcome::Unreadable),
        (Errno::OPNOTSUPP, DiscoveryOutcome::Unreadable),
        (Errno::MFILE, DiscoveryOutcome::Unreadable),
    ] {
        assert_eq!(discovery::map_leaf_open(errno), expected, "{errno:?}");
    }
    for (errno, expected) in [
        (Errno::NOENT, ResourceProbeOutcome::Missing),
        (Errno::NOTDIR, ResourceProbeOutcome::Missing),
        (Errno::LOOP, ResourceProbeOutcome::Rejected),
        (Errno::ISDIR, ResourceProbeOutcome::Rejected),
        (Errno::ACCESS, ResourceProbeOutcome::Unreadable),
        (Errno::PERM, ResourceProbeOutcome::Unreadable),
        (Errno::IO, ResourceProbeOutcome::Unreadable),
        (Errno::NOSYS, ResourceProbeOutcome::Unreadable),
        (Errno::INVAL, ResourceProbeOutcome::Unreadable),
        (Errno::OPNOTSUPP, ResourceProbeOutcome::Unreadable),
        (Errno::MFILE, ResourceProbeOutcome::Unreadable),
        (Errno::NOMEM, ResourceProbeOutcome::Unreadable),
    ] {
        assert_eq!(resource::map_leaf_open(errno), expected, "{errno:?}");
    }
    for (errno, expected) in [
        (Errno::NOENT, ResourceProbeOutcome::Rejected),
        (Errno::NOTDIR, ResourceProbeOutcome::Rejected),
        (Errno::LOOP, ResourceProbeOutcome::Rejected),
        (Errno::ISDIR, ResourceProbeOutcome::Rejected),
        (Errno::ACCESS, ResourceProbeOutcome::Unreadable),
        (Errno::PERM, ResourceProbeOutcome::Unreadable),
        (Errno::IO, ResourceProbeOutcome::Unreadable),
        (Errno::NOSYS, ResourceProbeOutcome::Unreadable),
        (Errno::INVAL, ResourceProbeOutcome::Unreadable),
        (Errno::OPNOTSUPP, ResourceProbeOutcome::Unreadable),
        (Errno::MFILE, ResourceProbeOutcome::Unreadable),
        (Errno::NOMEM, ResourceProbeOutcome::Unreadable),
    ] {
        assert_eq!(resource::map_reresolve(errno), expected, "{errno:?}");
    }
}

#[test]
fn root_open_injection_never_falls_back_and_fstat_failure_is_unavailable() {
    let fixture = Fixture::new("root-seam");
    fixture.write("engine.json", b"m");
    let root = fixture.root.as_os_str();
    for (errno, expected) in [
        (Errno::NOSYS, LinuxEnginePackOpenError::RootUnsupported),
        (Errno::INVAL, LinuxEnginePackOpenError::RootUnsupported),
        (Errno::OPNOTSUPP, LinuxEnginePackOpenError::RootUnsupported),
        (Errno::IO, LinuxEnginePackOpenError::RootUnavailable),
        (
            Errno::ACCESS,
            LinuxEnginePackOpenError::RootPermissionDenied,
        ),
        (Errno::LOOP, LinuxEnginePackOpenError::RootUnsafePath),
    ] {
        let _guard = inject_errno(Point::RootOpen, errno);
        assert_eq!(
            LinuxEnginePackScope::open(root, &mappings()).unwrap_err(),
            expected,
            "{errno:?}"
        );
    }
    assert!(LinuxEnginePackScope::open(root, &mappings()).is_ok());
    {
        let _guard = inject_errno(Point::RootFstat, Errno::IO);
        assert_eq!(
            LinuxEnginePackScope::from_directory(fixture.root_fd(), &mappings()).unwrap_err(),
            LinuxEnginePackOpenError::RootUnavailable
        );
    }
    let scope = LinuxEnginePackScope::from_directory(fixture.root_fd(), &mappings()).unwrap();
    assert_eq!(
        scope.discover(&DiscoveryRequest::new(engine_id()), &CancelFlag::new()),
        DiscoveryOutcome::Found(nekooffice_engine_pack::ManifestBytes::new(b"m".to_vec()).unwrap())
    );
}

#[test]
fn leaf_open_and_fstat_faults_map_per_adapter_stage() {
    let fixture = Fixture::new("leaf-seam");
    fixture.write("engine.json", b"hello");
    fixture.write("worker", b"hello");
    let scope = scope_for(&fixture);
    for (errno, expected) in [
        (Errno::NOENT, DiscoveryOutcome::Missing),
        (Errno::NOTDIR, DiscoveryOutcome::Missing),
        (Errno::LOOP, DiscoveryOutcome::Unreadable),
        (Errno::ACCESS, DiscoveryOutcome::Unreadable),
        (Errno::IO, DiscoveryOutcome::Unreadable),
        (Errno::NOSYS, DiscoveryOutcome::Unreadable),
        (Errno::MFILE, DiscoveryOutcome::Unreadable),
    ] {
        let _guard = inject_errno(Point::LeafOpen, errno);
        assert_eq!(discover(&scope), expected, "{errno:?}");
    }
    for (errno, expected) in [
        (Errno::NOENT, ResourceProbeOutcome::Missing),
        (Errno::NOTDIR, ResourceProbeOutcome::Missing),
        (Errno::LOOP, ResourceProbeOutcome::Rejected),
        (Errno::ISDIR, ResourceProbeOutcome::Rejected),
        (Errno::ACCESS, ResourceProbeOutcome::Unreadable),
        (Errno::PERM, ResourceProbeOutcome::Unreadable),
        (Errno::IO, ResourceProbeOutcome::Unreadable),
        (Errno::NOSYS, ResourceProbeOutcome::Unreadable),
        (Errno::INVAL, ResourceProbeOutcome::Unreadable),
        (Errno::OPNOTSUPP, ResourceProbeOutcome::Unreadable),
        (Errno::MFILE, ResourceProbeOutcome::Unreadable),
    ] {
        let _guard = inject_errno(Point::LeafOpen, errno);
        assert_eq!(
            probe(&scope, entry("worker", b"hello")),
            expected,
            "{errno:?}"
        );
    }
    for (point, errno, expected) in [
        (
            Point::LeafFstat,
            Errno::IO,
            ResourceProbeOutcome::Unreadable,
        ),
        (
            Point::PostFstat,
            Errno::IO,
            ResourceProbeOutcome::Unreadable,
        ),
        (
            Point::ReresolveFstat,
            Errno::IO,
            ResourceProbeOutcome::Unreadable,
        ),
    ] {
        let _guard = inject_errno(point, errno);
        assert_eq!(probe(&scope, entry("worker", b"hello")), expected);
    }
    for (point, errno) in [
        (Point::LeafFstat, Errno::IO),
        (Point::PostFstat, Errno::IO),
        (Point::ReresolveFstat, Errno::IO),
        (Point::ReresolveOpen, Errno::IO),
        (Point::ReresolveOpen, Errno::NOSYS),
        (Point::ReresolveOpen, Errno::NOENT),
    ] {
        let _guard = inject_errno(point, errno);
        assert_eq!(
            discover(&scope),
            DiscoveryOutcome::Unreadable,
            "{point:?} {errno:?}"
        );
    }
    for (errno, expected) in [
        (Errno::NOENT, ResourceProbeOutcome::Rejected),
        (Errno::LOOP, ResourceProbeOutcome::Rejected),
        (Errno::ACCESS, ResourceProbeOutcome::Unreadable),
        (Errno::PERM, ResourceProbeOutcome::Unreadable),
        (Errno::IO, ResourceProbeOutcome::Unreadable),
        (Errno::NOSYS, ResourceProbeOutcome::Unreadable),
        (Errno::INVAL, ResourceProbeOutcome::Unreadable),
        (Errno::OPNOTSUPP, ResourceProbeOutcome::Unreadable),
    ] {
        let _guard = inject_errno(Point::ReresolveOpen, errno);
        assert_eq!(
            probe(&scope, entry("worker", b"hello")),
            expected,
            "{errno:?}"
        );
    }
}

#[test]
fn cancellation_gates_cover_every_adapter_boundary() {
    let fixture = Fixture::new("cancel-gates");
    fixture.write("engine.json", b"hello");
    fixture.write("worker", b"hello");
    let scope = scope_for(&fixture);
    let request = ResourceProbeRequest::new(engine_id(), entry("worker", b"hello"));
    let gates = [
        (Point::AfterLeafOpen, Point::LeafFstat),
        (Point::AfterLeafFstat, Point::BeforeChunk),
        (Point::BeforeChunk, Point::AfterChunk),
        (Point::AfterChunk, Point::BeforePostFstat),
        (Point::BeforePostFstat, Point::PostFstat),
        (Point::AfterPostFstat, Point::BeforeReresolve),
        (Point::BeforeReresolve, Point::ReresolveOpen),
        (Point::AfterReresolve, Point::ReresolveFstat),
        (Point::AfterReresolveFstat, Point::BeforeReturn),
    ];
    reset();
    for (point, later) in gates {
        let cancel = CancelFlag::new();
        let _guard = cancel_at(point, &cancel);
        assert_eq!(
            scope.discover(&DiscoveryRequest::new(engine_id()), &cancel),
            DiscoveryOutcome::Cancelled,
            "{point:?}"
        );
        assert_eq!(hits(later), 0, "{point:?} reached {later:?}");
    }
    for (point, later) in gates {
        let cancel = CancelFlag::new();
        let _guard = cancel_at(point, &cancel);
        assert_eq!(
            scope.probe(&request, &cancel),
            ResourceProbeOutcome::Cancelled,
            "{point:?}"
        );
        assert_eq!(hits(later), 0, "{point:?} reached {later:?}");
    }
    reset();
    let pre = CancelFlag::new();
    pre.cancel();
    assert_eq!(
        scope.discover(&DiscoveryRequest::new(engine_id()), &pre),
        DiscoveryOutcome::Cancelled
    );
    assert_eq!(hits(Point::LeafOpen), 0);
    assert_eq!(scope.probe(&request, &pre), ResourceProbeOutcome::Cancelled);
    assert_eq!(hits(Point::LeafOpen), 0);
    {
        let cancel = CancelFlag::new();
        let _guard = cancel_at(Point::BeforeReturn, &cancel);
        assert_eq!(
            scope.discover(&DiscoveryRequest::new(engine_id()), &cancel),
            DiscoveryOutcome::Cancelled
        );
    }
    {
        let cancel = CancelFlag::new();
        let _guard = cancel_at(Point::BeforeReturn, &cancel);
        let wrong =
            ResourceProbeRequest::new(engine_id(), entry_with("worker", 5, digest(b"wrong")));
        assert_eq!(
            scope.probe(&wrong, &cancel),
            ResourceProbeOutcome::Cancelled
        );
    }
}

fn with_cancel_and_fault(point: Point, fault_point: Point, run: impl FnOnce(&CancelFlag)) {
    reset();
    let cancel = CancelFlag::new();
    let _action = cancel_at(point, &cancel);
    let _errno = inject_errno(fault_point, Errno::IO);
    run(&cancel);
    if point != fault_point {
        assert_eq!(hits(fault_point), 0, "{point:?} reached {fault_point:?}");
    }
}

#[test]
fn cancellation_wins_over_same_gate_failures_and_digest_mismatch() {
    let fixture = Fixture::new("cancel-precedence");
    fixture.write("engine.json", b"hello");
    fixture.write("worker", b"hello");
    let scope = scope_for(&fixture);
    reset();
    let pre = CancelFlag::new();
    pre.cancel();
    let unknown = DiscoveryRequest::new(EngineId::parse("unknown-engine").unwrap());
    assert_eq!(scope.discover(&unknown, &pre), DiscoveryOutcome::Cancelled);
    assert_eq!(hits(Point::LeafOpen), 0);

    for (point, fault) in [
        (Point::LeafOpen, Point::LeafOpen),
        (Point::LeafFstat, Point::LeafFstat),
        (Point::BeforePostFstat, Point::PostFstat),
        (Point::BeforeReresolve, Point::ReresolveOpen),
    ] {
        with_cancel_and_fault(point, fault, |cancel| {
            assert_eq!(
                scope.discover(&DiscoveryRequest::new(engine_id()), cancel),
                DiscoveryOutcome::Cancelled,
                "{point:?}"
            );
        });
    }
    for (point, fault) in [
        (Point::LeafOpen, Point::LeafOpen),
        (Point::AfterReresolve, Point::ReresolveFstat),
    ] {
        with_cancel_and_fault(point, fault, |cancel| {
            let request = ResourceProbeRequest::new(engine_id(), entry("worker", b"hello"));
            assert_eq!(
                scope.probe(&request, cancel),
                ResourceProbeOutcome::Cancelled,
                "{point:?}"
            );
        });
    }
    reset();
    let cancel = CancelFlag::new();
    let _guard = cancel_at(Point::BeforeReturn, &cancel);
    let wrong = ResourceProbeRequest::new(engine_id(), entry_with("worker", 5, digest(b"wrong")));
    assert_eq!(
        scope.probe(&wrong, &cancel),
        ResourceProbeOutcome::Cancelled
    );
    drop(_guard);
    let after = CancelFlag::new();
    let request = ResourceProbeRequest::new(engine_id(), entry("worker", b"hello"));
    assert_eq!(scope.probe(&request, &after), ResourceProbeOutcome::Match);
    after.cancel();
    assert_eq!(
        scope.probe(&request, &after),
        ResourceProbeOutcome::Cancelled
    );
}

#[test]
fn multi_chunk_cancellation_stops_before_second_chunk() {
    use DiscoveryOutcome::Cancelled as DiscoverCancelled;
    use ResourceProbeOutcome::Cancelled as ProbeCancelled;
    let fixture = Fixture::new("multi-chunk");
    let big = vec![b'a'; 20_000];
    fixture.write("engine.json", &big);
    fixture.write("worker", &big);
    let scope = scope_for(&fixture);
    let req = DiscoveryRequest::new(engine_id());
    for point in [Point::BeforeChunk, Point::AfterChunk] {
        reset();
        let cancel = CancelFlag::new();
        let _guard = cancel_at(point, &cancel);
        let after = usize::from(point == Point::AfterChunk);
        assert_eq!(scope.discover(&req, &cancel), DiscoverCancelled);
        assert_eq!(hits(Point::BeforeChunk), 1, "{point:?}");
        assert_eq!(hits(Point::AfterChunk), after);
    }
    let request = ResourceProbeRequest::new(engine_id(), entry("worker", &big));
    for point in [Point::BeforeChunk, Point::AfterChunk] {
        reset();
        let cancel = CancelFlag::new();
        let _guard = cancel_at(point, &cancel);
        let after = usize::from(point == Point::AfterChunk);
        assert_eq!(scope.probe(&request, &cancel), ProbeCancelled, "{point:?}");
        assert_eq!(hits(Point::BeforeChunk), 1, "{point:?}");
        assert_eq!(hits(Point::AfterChunk), after);
    }
}

#[test]
fn post_read_recheck_detects_growth_truncation_replacement_and_deletion() {
    use DiscoveryOutcome::{TooLarge, Unreadable};
    use ResourceProbeOutcome::Rejected;
    let fixture = Fixture::new("post-read");
    fixture.write("worker", b"hello-world");
    let scope = scope_for(&fixture);
    let path = fixture.path("engine.json");
    let victim = fixture.path("victim");
    let probe_victim = fixture.path("victim-worker");
    let discovery_cases = [
        (Point::BeforeChunk, Mutation::Append(b"-grown"), Unreadable),
        (Point::BeforeChunk, Mutation::Truncate(3), Unreadable),
        (
            Point::BeforeChunk,
            Mutation::Truncate((MAX_MANIFEST_BYTES + 1) as u64),
            TooLarge {
                limit: MAX_MANIFEST_BYTES,
            },
        ),
        (
            Point::BeforePostFstat,
            Mutation::Replace(b"hello-world"),
            Unreadable,
        ),
        (Point::BeforeReresolve, Mutation::Delete, Unreadable),
        (Point::BeforeReresolve, Mutation::Symlink, Unreadable),
    ];
    for (point, mutation, expected) in discovery_cases {
        fixture.write("engine.json", b"hello-world");
        if matches!(mutation, Mutation::Symlink) {
            fs::write(&victim, b"hello-world").unwrap();
        }
        let target = path.clone();
        let victim = victim.clone();
        let _guard = inject_action(point, move || apply(mutation, &target, &victim));
        assert_eq!(discover(&scope), expected, "{point:?} {mutation:?}");
    }
    let probe_cases = [
        (Point::BeforeChunk, Mutation::Append(b"-grown"), Rejected),
        (Point::BeforeChunk, Mutation::Truncate(3), Rejected),
        (Point::BeforePostFstat, Mutation::Append(b"!"), Rejected),
        (
            Point::BeforePostFstat,
            Mutation::Replace(b"hello-world"),
            Rejected,
        ),
        (Point::BeforeReresolve, Mutation::Delete, Rejected),
        (Point::BeforeReresolve, Mutation::Symlink, Rejected),
    ];
    for (point, mutation, expected) in probe_cases {
        fixture.write("worker", b"hello-world");
        if matches!(mutation, Mutation::Symlink) {
            fs::write(&probe_victim, b"hello-world").unwrap();
        }
        let target = fixture.path("worker");
        let victim = probe_victim.clone();
        let _guard = inject_action(point, move || apply(mutation, &target, &victim));
        assert_eq!(
            probe(&scope, entry("worker", b"hello-world")),
            expected,
            "{point:?} {mutation:?}"
        );
    }
}

#[test]
fn seam_delay_hook_runs_without_changing_outcomes() {
    let fixture = Fixture::new("delay");
    fixture.write("engine.json", b"hello");
    fixture.write("worker", b"hello");
    let scope = scope_for(&fixture);
    let start = Instant::now();
    {
        let _guard = inject_delay(Point::BeforeChunk, Duration::from_millis(20));
        assert_eq!(
            discover(&scope),
            DiscoveryOutcome::Found(
                nekooffice_engine_pack::ManifestBytes::new(b"hello".to_vec()).unwrap()
            )
        );
    }
    assert!(start.elapsed() >= Duration::from_millis(10));
    {
        let _guard = inject_delay(Point::BeforePostFstat, Duration::from_millis(10));
        assert_eq!(
            probe(&scope, entry("worker", b"hello")),
            ResourceProbeOutcome::Match
        );
    }
}

#[test]
fn check_pack_observes_cancellation_during_discovery_and_probe() {
    let fixture = Fixture::new("check-cancel");
    let worker = b"worker-bytes";
    fixture.write("worker", worker);
    let manifest = fixture_manifest(vec![entry("worker", worker)]);
    fixture.write("engine.json", &manifest.encode_canonical());
    let scope = scope_for(&fixture);
    let request = DiscoveryRequest::new(engine_id());
    let query = matching_query();
    for point in [
        Point::AfterLeafOpen,
        Point::AfterLeafFstat,
        Point::BeforeChunk,
    ] {
        let cancel = CancelFlag::new();
        let _guard = cancel_at(point, &cancel);
        assert_eq!(
            check_pack(&scope, &scope, &request, &query, &cancel),
            PackCheckOutcome::Cancelled,
            "{point:?}"
        );
    }
    for point in [
        Point::AfterLeafFstat,
        Point::BeforePostFstat,
        Point::BeforeReturn,
    ] {
        let cancel = CancelFlag::new();
        let clone = cancel.clone();
        let _guard = inject_action_nth(point, 2, move || clone.cancel());
        assert_eq!(
            check_pack(&scope, &scope, &request, &query, &cancel),
            PackCheckOutcome::Cancelled,
            "{point:?}"
        );
        assert_eq!(hits(Point::LeafOpen), 2, "probe reached for {point:?}");
    }
}
