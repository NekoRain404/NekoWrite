use std::fs;
use std::os::unix::fs::symlink;
use std::sync::mpsc;
use std::time::Duration;

use nekooffice_engine_pack::{CancelFlag, EnginePackResourceProbePort, ResourceProbeOutcome};
use nekooffice_platform::LinuxEnginePackScope;

use super::support::{Fixture, engine, entry, entry_for, probe_request, rel, sha_digest};

fn mappings(
    path: &str,
) -> Vec<(
    nekooffice_engine_pack::EngineId,
    nekooffice_engine_pack::ResourcePath,
)> {
    vec![(engine("fixture-engine"), rel(path))]
}

fn scope_for(fixture: &Fixture, manifest_path: &str) -> LinuxEnginePackScope {
    LinuxEnginePackScope::open(fixture.root_os(), &mappings(manifest_path)).unwrap()
}

fn probe(
    scope: &LinuxEnginePackScope,
    entry: nekooffice_engine_pack::ResourceEntry,
) -> ResourceProbeOutcome {
    scope.probe(&probe_request("fixture-engine", entry), &CancelFlag::new())
}

#[test]
fn matches_exact_regular_resource_bytes() {
    let fixture = Fixture::new("probe-match");
    fixture.write("manifest.json", b"manifest");
    let bytes = b"resource payload";
    fixture.write("bin/worker", bytes);
    let scope = scope_for(&fixture, "manifest.json");
    assert_eq!(
        probe(&scope, entry_for("r1", "bin/worker", bytes)),
        ResourceProbeOutcome::Match
    );
    assert_eq!(
        probe(&scope, entry_for("r2", "missing-worker", bytes)),
        ResourceProbeOutcome::Missing
    );
}

#[test]
fn directory_and_fifo_are_rejected_without_blocking() {
    let fixture = Fixture::new("probe-special");
    fixture.write("manifest.json", b"m");
    let scope = scope_for(&fixture, "manifest.json");
    fs::create_dir(fixture.path("bin")).unwrap();
    assert_eq!(
        probe(&scope, entry("r1", "bin", 0, sha_digest(b""))),
        ResourceProbeOutcome::Rejected
    );

    fixture.fifo("pipe");
    let fifo_entry = entry("r2", "pipe", 0, sha_digest(b""));
    let (sender, receiver) = mpsc::channel();
    let scope_handle = scope;
    let request = probe_request("fixture-engine", fifo_entry);
    std::thread::spawn(move || {
        let outcome = scope_handle.probe(&request, &CancelFlag::new());
        let _ = sender.send(outcome);
    });
    let outcome = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("FIFO probe must not block");
    assert_eq!(outcome, ResourceProbeOutcome::Rejected);
    fs::remove_file(fixture.path("pipe")).unwrap();
}

#[test]
fn leaf_and_intermediate_symlinks_are_rejected() {
    let fixture = Fixture::new("probe-symlink");
    fixture.write("manifest.json", b"m");
    fixture.write("victim", b"victim bytes");
    let scope = scope_for(&fixture, "manifest.json");
    symlink(fixture.path("victim"), fixture.path("leaf-link")).unwrap();
    assert_eq!(
        probe(&scope, entry_for("r1", "leaf-link", b"victim bytes")),
        ResourceProbeOutcome::Rejected
    );

    let real = fixture.path("real-dir");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("worker"), b"worker bytes").unwrap();
    symlink(&real, fixture.path("dir-link")).unwrap();
    assert_eq!(
        probe(&scope, entry_for("r2", "dir-link/worker", b"worker bytes")),
        ResourceProbeOutcome::Rejected
    );
    assert_eq!(fs::read(fixture.path("victim")).unwrap(), b"victim bytes");
}

#[test]
fn size_smaller_and_larger_report_actual_and_digest_mismatch_reports_actual() {
    let fixture = Fixture::new("probe-mismatch");
    fixture.write("manifest.json", b"m");
    let bytes = b"12345678";
    fixture.write("data.bin", bytes);
    let scope = scope_for(&fixture, "manifest.json");
    assert_eq!(
        probe(&scope, entry_for("r1", "data.bin", b"1234")),
        ResourceProbeOutcome::SizeMismatch { actual: 8 }
    );
    assert_eq!(
        probe(&scope, entry_for("r2", "data.bin", b"1234567890")),
        ResourceProbeOutcome::SizeMismatch { actual: 8 }
    );
    let wrong = sha_digest(b"wrong bytes!!");
    let expected = entry("r3", "data.bin", 8, wrong);
    assert_eq!(
        probe(&scope, expected),
        ResourceProbeOutcome::DigestMismatch {
            actual: sha_digest(bytes)
        }
    );
}

#[test]
fn pre_cancelled_probe_returns_cancelled_before_missing() {
    let fixture = Fixture::new("probe-cancel");
    fixture.write("manifest.json", b"m");
    let scope = scope_for(&fixture, "manifest.json");
    let cancel = CancelFlag::new();
    cancel.cancel();
    let request = probe_request(
        "fixture-engine",
        entry("r1", "does-not-exist", 0, sha_digest(b"")),
    );
    assert_eq!(
        scope.probe(&request, &cancel),
        ResourceProbeOutcome::Cancelled
    );
}

#[test]
fn unreadable_leaf_permission_maps_to_unreadable() {
    if rustix::process::geteuid().as_raw() == 0 {
        eprintln!("blocked: running as root cannot observe EACCES");
        return;
    }
    let fixture = Fixture::new("probe-perm");
    fixture.write("manifest.json", b"m");
    fixture.write("worker", b"secret");
    let scope = scope_for(&fixture, "manifest.json");
    fs::set_permissions(
        fixture.path("worker"),
        std::os::unix::fs::PermissionsExt::from_mode(0o000),
    )
    .unwrap();
    assert_eq!(
        probe(&scope, entry_for("r1", "worker", b"secret")),
        ResourceProbeOutcome::Unreadable
    );
    fs::set_permissions(
        fixture.path("worker"),
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .unwrap();
}
