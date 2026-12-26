use std::sync::{Arc, Barrier, mpsc};
use std::time::Duration;

use nekooffice_engine_pack::{
    CancelFlag, DiscoveryOutcome, EnginePackDiscoveryPort, EnginePackResourceProbePort,
    ManifestBytes, ResourceProbeOutcome,
};
use nekooffice_platform::LinuxEnginePackScope;

use super::support::{Fixture, discover_request, engine, entry_for, probe_request, rel};

fn scope_for(fixture: &Fixture) -> Arc<LinuxEnginePackScope> {
    Arc::new(
        LinuxEnginePackScope::open(
            fixture.root_os(),
            &[(engine("fixture-engine"), rel("engine.json"))],
        )
        .unwrap(),
    )
}

#[test]
fn scope_is_send_sync_and_concurrent_calls_agree() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<LinuxEnginePackScope>();

    let fixture = Fixture::new("concurrent");
    let manifest = b"concurrent-manifest";
    let worker = b"concurrent-worker";
    fixture.write("engine.json", manifest);
    fixture.write("bin/worker", worker);
    let scope = scope_for(&fixture);
    let barrier = Arc::new(Barrier::new(8));
    let expected_manifest = ManifestBytes::new(manifest.to_vec()).unwrap();
    let mut handles = Vec::new();
    for _ in 0..8 {
        let scope = Arc::clone(&scope);
        let barrier = Arc::clone(&barrier);
        let expected_manifest = expected_manifest.clone();
        handles.push(std::thread::spawn(move || {
            barrier.wait();
            let cancel = CancelFlag::new();
            for _ in 0..16 {
                assert_eq!(
                    scope.discover(&discover_request("fixture-engine"), &cancel),
                    DiscoveryOutcome::Found(expected_manifest.clone())
                );
                assert_eq!(
                    scope.probe(
                        &probe_request("fixture-engine", entry_for("r1", "bin/worker", worker),),
                        &cancel,
                    ),
                    ResourceProbeOutcome::Match
                );
            }
        }));
    }
    for handle in handles {
        handle.join().expect("worker joins");
    }
}

#[test]
fn cancellation_from_another_thread_is_observed() {
    let fixture = Fixture::new("concurrent-cancel");
    fixture.write("engine.json", b"m");
    fixture.write("bin/worker", b"worker");
    let scope = scope_for(&fixture);
    let cancel = CancelFlag::new();
    let barrier = Arc::new(Barrier::new(2));
    let worker_cancel = cancel.clone();
    let worker_barrier = Arc::clone(&barrier);
    let (sender, receiver) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        worker_barrier.wait();
        let request = probe_request("fixture-engine", entry_for("r1", "bin/worker", b"worker"));
        let mut seen_cancelled = false;
        for _ in 0..100_000 {
            match scope.probe(&request, &worker_cancel) {
                ResourceProbeOutcome::Cancelled => {
                    seen_cancelled = true;
                    break;
                }
                ResourceProbeOutcome::Match => {}
                other => panic!("unexpected concurrent outcome: {other:?}"),
            }
        }
        let _ = sender.send(seen_cancelled);
    });
    barrier.wait();
    cancel.cancel();
    let observed = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("worker observes cancellation");
    worker.join().expect("worker joins");
    assert!(observed);
}
