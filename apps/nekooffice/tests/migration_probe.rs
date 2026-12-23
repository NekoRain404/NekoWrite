//! NKO-118/129 real Linux filesystem boundary probe for the migration marker.
//!
//! The app composition boundary already depends on both migration and the
//! Linux probe adapter. FIFO creation is omitted: std has no mkfifo and this
//! test must not add dependencies, use unsafe or shell out.

#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_migration::preflight::{MIGRATION_MARKER_ID, Preflight, PreflightSummary};
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID,
    StartupEnvironment, discover_read_only, plan_from_environment,
};
use nekooffice_platform::startup_probe::LinuxRootProbe;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let base = fixture_base();
        fs::create_dir_all(&base).expect("create fixture base");
        let base = fs::canonicalize(&base).expect("canonicalize fixture base");
        for _ in 0..100 {
            let root = base.join(format!(
                "nko118-real-probe-{label}-{}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("system time")
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Self { root },
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create fixture {root:?}: {error}"),
            }
        }
        panic!("could not create exclusive fixture directory");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn fixture_base() -> PathBuf {
    if let Some(path) = std::env::var_os("CARGO_TARGET_TMPDIR") {
        return PathBuf::from(path).join("nko118-real-probe");
    }
    if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(path).join("nko118-real-probe");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko118-real-probe")
}

#[derive(Debug, PartialEq, Eq)]
enum SnapshotEntry {
    Directory { mode: u32, names: Vec<Vec<u8>> },
    File { mode: u32, bytes: Vec<u8> },
    Symlink { target: Vec<u8> },
    Other { mode: u32 },
}

fn snapshot(root: &Path) -> BTreeMap<Vec<u8>, SnapshotEntry> {
    fn visit(path: &Path, entries: &mut BTreeMap<Vec<u8>, SnapshotEntry>) {
        let metadata = fs::symlink_metadata(path).expect("snapshot metadata");
        let file_type = metadata.file_type();
        let key = path.as_os_str().as_bytes().to_vec();
        let mode = metadata.mode() & 0o7777;
        if file_type.is_symlink() {
            let target = fs::read_link(path)
                .expect("read symlink")
                .into_os_string()
                .as_bytes()
                .to_vec();
            entries.insert(key, SnapshotEntry::Symlink { target });
        } else if file_type.is_dir() {
            let mut children: Vec<PathBuf> = fs::read_dir(path)
                .expect("read directory")
                .map(|entry| entry.expect("directory entry").path())
                .collect();
            children.sort();
            let names = children
                .iter()
                .map(|child| child.file_name().expect("child name").as_bytes().to_vec())
                .collect();
            entries.insert(key, SnapshotEntry::Directory { mode, names });
            for child in children {
                visit(&child, entries);
            }
        } else if file_type.is_file() {
            entries.insert(
                key,
                SnapshotEntry::File {
                    mode,
                    bytes: fs::read(path).expect("read snapshot file"),
                },
            );
        } else {
            entries.insert(key, SnapshotEntry::Other { mode });
        }
    }

    let mut entries = BTreeMap::new();
    visit(root, &mut entries);
    entries
}

fn expected_path(base: &[u8], leaf: &str) -> Vec<u8> {
    let mut bytes = base.to_vec();
    if !bytes.ends_with(b"/") {
        bytes.push(b'/');
    }
    bytes.extend_from_slice(leaf.as_bytes());
    bytes
}

fn raw_targets(preflight: &Preflight) -> Vec<(&'static str, Vec<u8>)> {
    preflight
        .targets()
        .into_iter()
        .map(|target| (target.id, target.root.as_os_str().as_bytes().to_vec()))
        .collect()
}

fn probe(base: &OsStr) -> (Preflight, Vec<CandidateOutcome>, PreflightSummary) {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(base.to_os_string()),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    assert_eq!(
        plan.candidates
            .iter()
            .map(|candidate| candidate.id)
            .collect::<Vec<_>>(),
        vec![NEKOFFICE_CANDIDATE_ID, LEGACY_CANDIDATE_ID]
    );
    let preflight = Preflight::from_plan(&plan).expect("valid plan has a preflight");
    let base_bytes = base.as_bytes();
    assert_eq!(
        raw_targets(&preflight),
        vec![
            (
                NEKOFFICE_CANDIDATE_ID,
                expected_path(base_bytes, "nekooffice")
            ),
            (
                LEGACY_CANDIDATE_ID,
                expected_path(base_bytes, "dev.nekowite.app")
            ),
            (
                MIGRATION_MARKER_ID,
                expected_path(base_bytes, "nekooffice.migration")
            ),
        ]
    );
    let outcomes = discover_read_only(&preflight.targets(), &LinuxRootProbe);
    assert_eq!(
        outcomes
            .iter()
            .map(|outcome| outcome.id)
            .collect::<Vec<_>>(),
        vec![
            NEKOFFICE_CANDIDATE_ID,
            LEGACY_CANDIDATE_ID,
            MIGRATION_MARKER_ID
        ]
    );
    let summary = preflight.summary(&outcomes);
    (preflight, outcomes, summary)
}

fn statuses(outcomes: &[CandidateOutcome]) -> Vec<CandidateStatus> {
    outcomes
        .iter()
        .map(|outcome| outcome.status.clone())
        .collect()
}

#[test]
fn absent_marker_reports_checked_targets_absent_without_touching_tree() {
    let fixture = Fixture::new("absent");
    let base = fixture.root.join("xdg");
    fs::create_dir(&base).expect("create xdg base");
    let before = snapshot(&fixture.root);

    let (_, outcomes, summary) = probe(base.as_os_str());
    assert_eq!(summary, PreflightSummary::CheckedTargetsAbsent);
    assert_eq!(
        statuses(&outcomes),
        vec![
            CandidateStatus::Absent,
            CandidateStatus::Absent,
            CandidateStatus::Absent
        ]
    );
    assert_eq!(snapshot(&fixture.root), before);
}

#[test]
fn marker_regular_file_with_content_requires_reconciliation_and_keeps_bytes() {
    let fixture = Fixture::new("file");
    let base = fixture.root.join("xdg");
    fs::create_dir(&base).expect("create xdg base");
    let marker = base.join("nekooffice.migration");
    let content: &[u8] = b"\xff\x00not-a-parsed-journal";
    fs::write(&marker, content).expect("write marker");
    let before = snapshot(&fixture.root);

    let (_, outcomes, summary) = probe(base.as_os_str());
    assert_eq!(summary, PreflightSummary::ReconciliationRequired);
    assert_eq!(
        statuses(&outcomes),
        vec![
            CandidateStatus::Absent,
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified
        ]
    );
    assert_eq!(fs::read(&marker).expect("read marker"), content);
    assert_eq!(snapshot(&fixture.root), before);
}

#[test]
fn marker_dangling_symlink_requires_reconciliation() {
    let fixture = Fixture::new("symlink");
    let base = fixture.root.join("xdg");
    fs::create_dir(&base).expect("create xdg base");
    let marker = base.join("nekooffice.migration");
    symlink("missing-marker-target", &marker).expect("create dangling marker symlink");
    let before = snapshot(&fixture.root);

    let (_, outcomes, summary) = probe(base.as_os_str());
    assert_eq!(summary, PreflightSummary::ReconciliationRequired);
    assert_eq!(
        statuses(&outcomes),
        vec![
            CandidateStatus::Absent,
            CandidateStatus::Absent,
            CandidateStatus::PresentUnverified
        ]
    );
    assert!(fs::symlink_metadata(base.join("missing-marker-target")).is_err());
    assert_eq!(snapshot(&fixture.root), before);
}

#[test]
fn parent_regular_file_enotdir_is_indeterminate() {
    let fixture = Fixture::new("enotdir");
    let parent = fixture.root.join("xdg");
    fs::write(&parent, b"regular file as data_home parent").expect("write parent file");
    let before = snapshot(&fixture.root);

    let (_, outcomes, summary) = probe(parent.as_os_str());
    assert_eq!(summary, PreflightSummary::Indeterminate);
    assert!(
        outcomes
            .iter()
            .all(|outcome| matches!(&outcome.status, CandidateStatus::Failed(_)))
    );
    assert_eq!(snapshot(&fixture.root), before);
}

#[test]
fn raw_non_utf8_data_home_keeps_target_bytes_and_existing_sentinels() {
    let fixture = Fixture::new("raw");
    let base_name = OsString::from_vec(b"data-\xff\xfe".to_vec());
    let base = fixture.root.join(&base_name);
    fs::create_dir(&base).expect("create raw xdg base");
    assert!(
        base.as_os_str().as_bytes().contains(&0xff) && base.as_os_str().as_bytes().contains(&0xfe)
    );
    let new_root = base.join("nekooffice");
    let legacy_root = base.join("dev.nekowite.app");
    fs::create_dir(&new_root).expect("create new root");
    fs::create_dir(&legacy_root).expect("create legacy root");
    let new_sentinel = new_root.join("sentinel.bin");
    let legacy_sentinel = legacy_root.join("sentinel.bin");
    let new_bytes: &[u8] = b"new-sentinel\x00\xff";
    let legacy_bytes: &[u8] = b"legacy-sentinel\x00\xfe";
    fs::write(&new_sentinel, new_bytes).expect("write new sentinel");
    fs::write(&legacy_sentinel, legacy_bytes).expect("write legacy sentinel");
    fs::write(base.join("nekooffice.migration"), b"pending").expect("write marker");
    let before = snapshot(&fixture.root);

    let (_, outcomes, summary) = probe(base.as_os_str());
    assert_eq!(summary, PreflightSummary::ReconciliationRequired);
    assert_eq!(
        statuses(&outcomes),
        vec![
            CandidateStatus::PresentUnverified,
            CandidateStatus::PresentUnverified,
            CandidateStatus::PresentUnverified
        ]
    );
    assert_eq!(
        fs::read(&new_sentinel).expect("read new sentinel"),
        new_bytes
    );
    assert_eq!(
        fs::read(&legacy_sentinel).expect("read legacy sentinel"),
        legacy_bytes
    );
    assert_eq!(snapshot(&fixture.root), before);
}
