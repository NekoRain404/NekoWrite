use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_engine_pack::{
    CancelFlag, DiscoveryOutcome, EnginePackDiscoveryPort, EnginePackResourceProbePort,
    ResourceProbeOutcome,
};
use nekooffice_platform::{LinuxEnginePackOpenError, LinuxEnginePackScope};

use super::support::{Fixture, discover_request, engine, entry_for, probe_request};

static NEXT_UTF8: AtomicU64 = AtomicU64::new(0);

fn mappings() -> Vec<(
    nekooffice_engine_pack::EngineId,
    nekooffice_engine_pack::ResourcePath,
)> {
    vec![(engine("fixture-engine"), super::support::rel("engine.json"))]
}

fn write_manifest(fixture: &Fixture, bytes: &[u8]) {
    fixture.write("engine.json", bytes);
}

#[test]
fn open_and_from_directory_accept_real_absolute_roots() {
    let fixture = Fixture::new("open");
    write_manifest(&fixture, b"{\"raw\":true}");
    let maps = mappings();
    let scope = LinuxEnginePackScope::open(fixture.root_os(), &maps).expect("open root");
    assert!(format!("{scope:?}").contains("manifests: 1"));

    let fd_scope =
        LinuxEnginePackScope::from_directory(fixture.root_fd(), &maps).expect("from_directory");
    let request = discover_request("fixture-engine");
    let cancel = CancelFlag::new();
    assert_eq!(
        scope.discover(&request, &cancel),
        DiscoveryOutcome::Found(
            nekooffice_engine_pack::ManifestBytes::new(b"{\"raw\":true}".to_vec()).unwrap()
        )
    );
    assert!(matches!(
        fd_scope.discover(&request, &cancel),
        DiscoveryOutcome::Found(_)
    ));
}

#[test]
fn non_utf8_root_is_accepted() {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let id = NEXT_UTF8.fetch_add(1, Ordering::SeqCst);
    let mut bytes = format!("nko-engine-pack-nonutf8-{}-{id}-", std::process::id()).into_bytes();
    bytes.push(0xff);
    bytes.push(b'x');
    let root = base.join(OsString::from_vec(bytes));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(root.join("engine.json"), b"non-utf8-root").unwrap();
    let maps = vec![(engine("fixture-engine"), super::support::rel("engine.json"))];
    let scope = LinuxEnginePackScope::open(root.as_os_str(), &maps).expect("non-utf8 root");
    assert_eq!(
        scope.discover(&discover_request("fixture-engine"), &CancelFlag::new()),
        DiscoveryOutcome::Found(
            nekooffice_engine_pack::ManifestBytes::new(b"non-utf8-root".to_vec()).unwrap()
        )
    );
    drop(scope);
    let _ = fs::set_permissions(&root, fs::Permissions::from_mode(0o700));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn lexical_root_policy_rejects_invalid_shapes() {
    let fixture = Fixture::new("lexical");
    let maps = mappings();
    let root_text = fixture.root.to_string_lossy().into_owned();
    let trailing = format!("{root_text}/");
    let double = format!("{root_text}//nested");
    let dot = format!("{root_text}/./nested");
    let dotdot = format!("{root_text}/../nested");
    let mut with_nul = fixture.root.as_os_str().to_os_string().into_vec();
    with_nul.push(0);
    with_nul.extend_from_slice(b"x");
    let cases: Vec<OsString> = vec![
        OsString::new(),
        OsString::from("relative/root"),
        OsString::from("/"),
        OsString::from(trailing),
        OsString::from(double),
        OsString::from(dot),
        OsString::from(dotdot),
        OsString::from_vec(with_nul),
    ];
    for case in cases {
        assert_eq!(
            LinuxEnginePackScope::open(case.as_os_str(), &maps).unwrap_err(),
            LinuxEnginePackOpenError::InvalidRoot,
            "{case:?}"
        );
    }
    assert_eq!(
        LinuxEnginePackScope::from_directory(fixture.root_fd(), &[]).unwrap_err(),
        LinuxEnginePackOpenError::NoManifests
    );
}

#[test]
fn missing_file_symlink_and_directory_roots_map_to_frozen_errors() {
    let fixture = Fixture::new("root-errors");
    let maps = mappings();
    let missing = fixture.path("missing");
    assert_eq!(
        LinuxEnginePackScope::open(missing.as_os_str(), &maps).unwrap_err(),
        LinuxEnginePackOpenError::RootMissing
    );
    let file = fixture.path("plain-file");
    fs::write(&file, b"x").unwrap();
    assert_eq!(
        LinuxEnginePackScope::open(file.as_os_str(), &maps).unwrap_err(),
        LinuxEnginePackOpenError::RootNotDirectory
    );
    let link = fixture.path("root-link");
    symlink(&fixture.root, &link).unwrap();
    assert_eq!(
        LinuxEnginePackScope::open(link.as_os_str(), &maps).unwrap_err(),
        LinuxEnginePackOpenError::RootUnsafePath
    );
    let parent_link = fixture.path("parent-link");
    symlink(&fixture.root, &parent_link).unwrap();
    let via_link = parent_link.join("child");
    fs::create_dir(&via_link).unwrap();
    assert_eq!(
        LinuxEnginePackScope::open(via_link.as_os_str(), &maps).unwrap_err(),
        LinuxEnginePackOpenError::RootUnsafePath
    );
    let file_fd = rustix::fs::open(
        &file,
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )
    .unwrap();
    assert_eq!(
        LinuxEnginePackScope::from_directory(file_fd, &maps).unwrap_err(),
        LinuxEnginePackOpenError::RootNotDirectory
    );
    if rustix::process::geteuid().as_raw() != 0 {
        let denied = fixture.path("denied");
        fs::create_dir(&denied).unwrap();
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(
            LinuxEnginePackScope::open(denied.as_os_str(), &maps).unwrap_err(),
            LinuxEnginePackOpenError::RootPermissionDenied
        );
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).unwrap();
    }
}

#[test]
fn manifests_policy_rejects_empty_and_duplicate_engines() {
    let fixture = Fixture::new("manifests-policy");
    assert_eq!(
        LinuxEnginePackScope::open(fixture.root_os(), &[]).unwrap_err(),
        LinuxEnginePackOpenError::NoManifests
    );
    let duplicate = vec![
        (engine("fixture-engine"), super::support::rel("a.json")),
        (engine("fixture-engine"), super::support::rel("b.json")),
    ];
    assert_eq!(
        LinuxEnginePackScope::open(fixture.root_os(), &duplicate).unwrap_err(),
        LinuxEnginePackOpenError::DuplicateEngine {
            engine: engine("fixture-engine")
        }
    );
    let distinct = vec![
        (engine("engine-a"), super::support::rel("a.json")),
        (engine("engine-b"), super::support::rel("b.json")),
    ];
    assert!(LinuxEnginePackScope::open(fixture.root_os(), &distinct).is_ok());
}

#[test]
fn held_root_fd_stays_anchored_after_root_rename_and_replacement() {
    let fixture = Fixture::new("anchored");
    write_manifest(&fixture, b"old-bytes");
    fixture.write("bin/worker", b"old-worker");
    let maps = mappings();
    let scope = LinuxEnginePackScope::open(fixture.root_os(), &maps).expect("open");
    let moved = fixture.root.with_extension("moved-away");
    let _ = fs::remove_dir_all(&moved);
    fs::rename(&fixture.root, &moved).unwrap();
    fs::create_dir(&fixture.root).unwrap();
    fs::set_permissions(&fixture.root, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(fixture.path("engine.json"), b"new-bytes").unwrap();
    fs::create_dir(fixture.path("bin")).unwrap();
    fs::write(fixture.path("bin/worker"), b"new-worker").unwrap();

    let cancel = CancelFlag::new();
    assert_eq!(
        scope.discover(&discover_request("fixture-engine"), &cancel),
        DiscoveryOutcome::Found(
            nekooffice_engine_pack::ManifestBytes::new(b"old-bytes".to_vec()).unwrap()
        )
    );
    let request = probe_request(
        "fixture-engine",
        entry_for("r1", "bin/worker", b"old-worker"),
    );
    let probe = scope.probe(&request, &cancel);
    assert_eq!(probe, ResourceProbeOutcome::Match);
    drop(scope);
    let _ = fs::remove_dir_all(&moved);
}

#[test]
fn debug_and_display_never_leak_the_raw_root_path() {
    let fixture = Fixture::new("redaction");
    write_manifest(&fixture, b"x");
    let maps = mappings();
    let scope = LinuxEnginePackScope::open(fixture.root_os(), &maps).expect("open");
    let debug = format!("{scope:?}");
    assert!(!debug.contains(&fixture.root.to_string_lossy().into_owned()));
    assert_eq!(
        <LinuxEnginePackOpenError as Clone>::clone(&LinuxEnginePackOpenError::InvalidRoot),
        LinuxEnginePackOpenError::InvalidRoot
    );
    fn assert_error<E: std::error::Error>() {}
    assert_error::<LinuxEnginePackOpenError>();
    let missing = fixture.path("gone");
    let error = LinuxEnginePackScope::open(missing.as_os_str(), &maps).unwrap_err();
    let text = format!("{error} {error:?}");
    assert!(!text.contains(&fixture.root.to_string_lossy().into_owned()));
    assert!(!text.contains("gone"));
}
