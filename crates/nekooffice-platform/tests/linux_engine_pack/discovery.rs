use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::sync::mpsc;
use std::time::Duration;

use nekooffice_engine_pack::{
    CancelFlag, DiscoveryOutcome, EnginePackDiscoveryPort, MAX_MANIFEST_BYTES, ManifestBytes,
};
use nekooffice_platform::LinuxEnginePackScope;

use super::support::{Fixture, discover_request, engine, rel};

fn mappings_for(
    path: &str,
) -> Vec<(
    nekooffice_engine_pack::EngineId,
    nekooffice_engine_pack::ResourcePath,
)> {
    vec![(engine("fixture-engine"), rel(path))]
}

fn discovered(scope: &LinuxEnginePackScope, engine_id: &str) -> DiscoveryOutcome {
    scope.discover(&discover_request(engine_id), &CancelFlag::new())
}

#[test]
fn raw_manifest_bytes_are_returned_without_json_parsing() {
    let fixture = Fixture::new("discovery-raw");
    let raw = b"not json \xff\x00 bytes".to_vec();
    fixture.write("engine.json", &raw);
    let scope =
        LinuxEnginePackScope::open(fixture.root_os(), &mappings_for("engine.json")).unwrap();
    assert_eq!(
        discovered(&scope, "fixture-engine"),
        DiscoveryOutcome::Found(ManifestBytes::new(raw.clone()).unwrap())
    );
    assert_eq!(
        discovered(&scope, "other-engine"),
        DiscoveryOutcome::Missing
    );
}

#[test]
fn missing_and_special_leaf_shapes_map_to_frozen_outcomes() {
    let fixture = Fixture::new("discovery-shapes");
    let scope =
        LinuxEnginePackScope::open(fixture.root_os(), &mappings_for("engine.json")).unwrap();
    assert_eq!(
        discovered(&scope, "fixture-engine"),
        DiscoveryOutcome::Missing
    );

    fs::create_dir(fixture.path("engine.json")).unwrap();
    assert_eq!(
        discovered(&scope, "fixture-engine"),
        DiscoveryOutcome::Unreadable
    );
    fs::remove_dir(fixture.path("engine.json")).unwrap();

    let victim = fixture.path("victim.json");
    fs::write(&victim, b"victim").unwrap();
    symlink(&victim, fixture.path("engine.json")).unwrap();
    assert_eq!(
        discovered(&scope, "fixture-engine"),
        DiscoveryOutcome::Unreadable
    );
    fs::remove_file(fixture.path("engine.json")).unwrap();

    let real = fixture.path("real");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("engine.json"), b"via-real").unwrap();
    symlink(&real, fixture.path("link")).unwrap();
    let linked_scope =
        LinuxEnginePackScope::open(fixture.root_os(), &mappings_for("link/engine.json")).unwrap();
    assert_eq!(
        discovered(&linked_scope, "fixture-engine"),
        DiscoveryOutcome::Unreadable
    );
    assert_eq!(
        discovered(
            &LinuxEnginePackScope::open(
                fixture.root_os(),
                &mappings_for("missing-dir/engine.json")
            )
            .unwrap(),
            "fixture-engine"
        ),
        DiscoveryOutcome::Missing
    );
}

#[test]
fn fifo_manifest_does_not_block_and_is_unreadable() {
    let fixture = Fixture::new("discovery-fifo");
    fixture.fifo("engine.json");
    let scope =
        LinuxEnginePackScope::open(fixture.root_os(), &mappings_for("engine.json")).unwrap();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let outcome = scope.discover(&discover_request("fixture-engine"), &CancelFlag::new());
        let _ = sender.send(outcome);
    });
    let outcome = receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("FIFO discovery must not block");
    assert_eq!(outcome, DiscoveryOutcome::Unreadable);
    fs::remove_file(fixture.path("engine.json")).unwrap();
}

#[test]
fn max_and_over_max_boundaries_use_size_only() {
    let fixture = Fixture::new("discovery-limits");
    let max_bytes = vec![b'a'; MAX_MANIFEST_BYTES];
    fixture.write("engine.json", &max_bytes);
    let scope =
        LinuxEnginePackScope::open(fixture.root_os(), &mappings_for("engine.json")).unwrap();
    assert_eq!(
        discovered(&scope, "fixture-engine"),
        DiscoveryOutcome::Found(ManifestBytes::new(max_bytes).unwrap())
    );

    let mut over = fs::OpenOptions::new()
        .write(true)
        .open(fixture.path("engine.json"))
        .unwrap();
    over.set_len((MAX_MANIFEST_BYTES + 1) as u64).unwrap();
    over.flush().unwrap();
    drop(over);
    assert_eq!(
        discovered(&scope, "fixture-engine"),
        DiscoveryOutcome::TooLarge {
            limit: MAX_MANIFEST_BYTES
        }
    );
}

#[test]
fn entry_cancellation_wins_over_missing_engine_and_unreadable_root() {
    let fixture = Fixture::new("discovery-cancel");
    fixture.write("engine.json", b"bytes");
    let scope =
        LinuxEnginePackScope::open(fixture.root_os(), &mappings_for("engine.json")).unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(
        scope.discover(&discover_request("unknown-engine"), &cancel),
        DiscoveryOutcome::Cancelled
    );
    assert_eq!(
        scope.discover(&discover_request("fixture-engine"), &cancel),
        DiscoveryOutcome::Cancelled
    );
}

#[test]
fn unreadable_leaf_permission_maps_to_unreadable() {
    if rustix::process::geteuid().as_raw() == 0 {
        eprintln!("blocked: running as root cannot observe EACCES");
        return;
    }
    let fixture = Fixture::new("discovery-perm");
    fixture.write("engine.json", b"secret");
    fs::set_permissions(
        fixture.path("engine.json"),
        fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    let scope =
        LinuxEnginePackScope::open(fixture.root_os(), &mappings_for("engine.json")).unwrap();
    assert_eq!(
        discovered(&scope, "fixture-engine"),
        DiscoveryOutcome::Unreadable
    );
    fs::set_permissions(
        fixture.path("engine.json"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
}
