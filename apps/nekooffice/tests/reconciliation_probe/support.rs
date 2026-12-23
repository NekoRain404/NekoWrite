//! Shared exclusive fixture, snapshot and binding helpers for the probe.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_migration::migration_intent::{
    MIGRATION_INTENT_CONFIRMATION_VERSION, MIGRATION_INTENT_FLAGS, MIGRATION_INTENT_KIND_PENDING,
    MIGRATION_INTENT_MAGIC, MIGRATION_INTENT_SCHEMA_VERSION, MIGRATION_MARKER_LEAF,
    MigrationIntentRecord,
};
use nekooffice_migration::preflight::{MIGRATION_MARKER_ID, Preflight, PreflightSummary};
use nekooffice_migration::reconciliation::{
    MigrationReviewOutcome, PendingMigrationBinding, RecordedIntentSummary,
    inspect_pending_migration,
};
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, LEGACY_CANDIDATE_ID, NEKOFFICE_CANDIDATE_ID,
    StartupEnvironment, plan_from_environment,
};
use nekooffice_platform::LinuxMarkerSlotPort;

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

pub(crate) struct Fixture {
    root: PathBuf,
}

impl Fixture {
    pub(crate) fn new(label: &str) -> Self {
        let base = fixture_base();
        fs::create_dir_all(&base).expect("create fixture base");
        let base = fs::canonicalize(&base).expect("canonicalize fixture base");
        for _ in 0..100 {
            let root = base.join(format!(
                "nko-reconciliation-probe.{label}.{}.{}.{}",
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

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn fixture_base() -> PathBuf {
    if let Some(path) = std::env::var_os("CARGO_TARGET_TMPDIR") {
        return PathBuf::from(path).join("nko-reconciliation-probe");
    }
    if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
        return PathBuf::from(path).join("nko-reconciliation-probe");
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../desktop/src-tauri/target")
        .join("nko-reconciliation-probe")
}

/// Populate one checked-location fixture base: optional legacy/new roots with
/// sentinel trees plus sibling files that read-only inspection must not touch.
pub(crate) fn populate_base(
    root: &Path,
    base_name: &OsStr,
    legacy: bool,
    new_root: bool,
) -> PathBuf {
    let base = root.join(base_name);
    fs::create_dir(&base).expect("create fixture slot base");
    if legacy {
        let legacy_root = base.join("dev.nekowite.app");
        fs::create_dir(&legacy_root).expect("create legacy root");
        fs::create_dir(legacy_root.join("sub")).expect("create legacy subdir");
        fs::write(legacy_root.join("sentinel.bin"), b"legacy sentinel\0\xFF")
            .expect("write legacy sentinel");
        fs::write(
            legacy_root.join("sub").join("nested.bin"),
            b"legacy nested\0\xFE",
        )
        .expect("write legacy nested sentinel");
    }
    if new_root {
        let new_root_path = base.join("nekooffice");
        fs::create_dir(&new_root_path).expect("create new root");
        fs::write(
            new_root_path.join("new-sentinel.bin"),
            b"new root sentinel\0\xFD",
        )
        .expect("write new root sentinel");
    }
    fs::write(base.join("existing-intent.bin"), b"intent sentinel\0\xFC")
        .expect("write intent sentinel");
    fs::write(
        base.join("pending-open.bin"),
        b"pending open sentinel\0\xFB",
    )
    .expect("write pending-open sentinel");
    base
}

pub(crate) fn ascii_base(root: &Path) -> PathBuf {
    populate_base(root, OsStr::new("base"), true, false)
}

pub(crate) fn preflight_for_base(base: &Path) -> Preflight {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(base.as_os_str().to_os_string()),
        home: None,
    });
    Preflight::from_plan(&plan).expect("fixture base yields a valid preflight")
}

pub(crate) fn checked_outcomes(
    new_status: CandidateStatus,
    legacy_status: CandidateStatus,
    marker_status: CandidateStatus,
) -> Vec<CandidateOutcome> {
    vec![
        CandidateOutcome {
            id: NEKOFFICE_CANDIDATE_ID,
            status: new_status,
        },
        CandidateOutcome {
            id: LEGACY_CANDIDATE_ID,
            status: legacy_status,
        },
        CandidateOutcome {
            id: MIGRATION_MARKER_ID,
            status: marker_status,
        },
    ]
}

/// Build the pending-binding from the legacy-only/new-only plus marker-present
/// checked snapshot combination.
pub(crate) fn pending_binding(
    base: &Path,
    new_status: CandidateStatus,
    legacy_status: CandidateStatus,
) -> PendingMigrationBinding {
    let preflight = preflight_for_base(base);
    let outcomes = checked_outcomes(
        new_status,
        legacy_status,
        CandidateStatus::PresentUnverified,
    );
    assert_eq!(
        preflight.summary(&outcomes),
        PreflightSummary::ReconciliationRequired,
        "fixture snapshot must require reconciliation"
    );
    PendingMigrationBinding::from_checked_pending(&preflight, &outcomes, 7, 11)
        .expect("checked pending binding")
}

pub(crate) fn legacy_only_binding(base: &Path) -> PendingMigrationBinding {
    pending_binding(
        base,
        CandidateStatus::Absent,
        CandidateStatus::PresentUnverified,
    )
}

/// Encode the fixed record layout independently of the private constructor;
/// every produced byte sequence is cross-checked through public decode.
pub(crate) fn encode_record(source: &[u8], target: &[u8], confirmation: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&MIGRATION_INTENT_MAGIC);
    bytes.extend_from_slice(&MIGRATION_INTENT_SCHEMA_VERSION.to_be_bytes());
    bytes.push(MIGRATION_INTENT_KIND_PENDING);
    bytes.push(MIGRATION_INTENT_FLAGS);
    for field in [source, target, confirmation] {
        let length = u32::try_from(field.len()).expect("fixture field fits u32");
        bytes.extend_from_slice(&length.to_be_bytes());
        bytes.extend_from_slice(field);
    }
    bytes
}

pub(crate) fn matching_record_bytes(binding: &PendingMigrationBinding) -> Vec<u8> {
    let bytes = encode_record(
        binding.source_raw().as_bytes(),
        binding.target_raw().as_bytes(),
        MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes(),
    );
    let decoded = MigrationIntentRecord::decode(&bytes).expect("valid matching record");
    assert_eq!(decoded.source(), binding.source_raw().as_bytes());
    assert_eq!(decoded.target(), binding.target_raw().as_bytes());
    assert_eq!(
        decoded.confirmation_version(),
        MIGRATION_INTENT_CONFIRMATION_VERSION.as_bytes()
    );
    bytes
}

pub(crate) fn marker_path(base: &Path) -> PathBuf {
    base.join(MIGRATION_MARKER_LEAF)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct EntryMeta {
    dev: u64,
    ino: u64,
    mode: u32,
    size: u64,
    mtime_ns: i128,
    ctime_ns: i128,
}

pub(crate) fn entry_meta(metadata: &fs::Metadata) -> EntryMeta {
    EntryMeta {
        dev: metadata.dev(),
        ino: metadata.ino(),
        mode: metadata.mode(),
        size: metadata.size(),
        mtime_ns: i128::from(metadata.mtime()) * 1_000_000_000 + i128::from(metadata.mtime_nsec()),
        ctime_ns: i128::from(metadata.ctime()) * 1_000_000_000 + i128::from(metadata.ctime_nsec()),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum EntryContent {
    Directory(Vec<OsString>),
    File(Option<Vec<u8>>),
    Symlink(PathBuf),
    Special(u32),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SnapshotEntry {
    meta: EntryMeta,
    content: EntryContent,
}

/// Recursive snapshot excluding atime. `include_bytes` skips regular-file
/// contents for permission fixtures where reading would be denied.
fn snapshot_tree_impl(root: &Path, include_bytes: bool) -> BTreeMap<PathBuf, SnapshotEntry> {
    fn visit(path: &Path, include_bytes: bool, entries: &mut BTreeMap<PathBuf, SnapshotEntry>) {
        let metadata = fs::symlink_metadata(path).expect("snapshot metadata");
        let file_type = metadata.file_type();
        let meta = entry_meta(&metadata);
        let content = if file_type.is_symlink() {
            EntryContent::Symlink(fs::read_link(path).expect("snapshot symlink target"))
        } else if file_type.is_dir() {
            let mut children = fs::read_dir(path)
                .expect("snapshot directory")
                .map(|entry| entry.expect("snapshot entry").path())
                .collect::<Vec<_>>();
            children.sort();
            let names = children
                .iter()
                .map(|child| child.file_name().expect("snapshot child name").to_owned())
                .collect();
            for child in children {
                visit(&child, include_bytes, entries);
            }
            EntryContent::Directory(names)
        } else if file_type.is_file() {
            EntryContent::File(include_bytes.then(|| fs::read(path).expect("snapshot file bytes")))
        } else {
            EntryContent::Special(metadata.mode() & 0o170000)
        };
        entries.insert(path.to_owned(), SnapshotEntry { meta, content });
    }

    let mut entries = BTreeMap::new();
    visit(root, include_bytes, &mut entries);
    entries
}

pub(crate) fn snapshot_tree(root: &Path) -> BTreeMap<PathBuf, SnapshotEntry> {
    snapshot_tree_impl(root, true)
}

pub(crate) fn snapshot_tree_metadata(root: &Path) -> BTreeMap<PathBuf, SnapshotEntry> {
    snapshot_tree_impl(root, false)
}

/// Metadata-only snapshot that stops before reading an unreadable directory's
/// children while still proving that directory's own stat is unchanged.
pub(crate) fn snapshot_without_descending(
    root: &Path,
    skip_children: &Path,
) -> BTreeMap<PathBuf, SnapshotEntry> {
    fn visit(path: &Path, skip_children: &Path, entries: &mut BTreeMap<PathBuf, SnapshotEntry>) {
        let metadata = fs::symlink_metadata(path).expect("snapshot metadata");
        let file_type = metadata.file_type();
        let meta = entry_meta(&metadata);
        let content = if file_type.is_symlink() {
            EntryContent::Symlink(fs::read_link(path).expect("snapshot symlink target"))
        } else if file_type.is_dir() {
            if path == skip_children {
                EntryContent::Directory(Vec::new())
            } else {
                let mut children = fs::read_dir(path)
                    .expect("snapshot directory")
                    .map(|entry| entry.expect("snapshot entry").path())
                    .collect::<Vec<_>>();
                children.sort();
                let names = children
                    .iter()
                    .map(|child| child.file_name().expect("snapshot child name").to_owned())
                    .collect();
                for child in children {
                    visit(&child, skip_children, entries);
                }
                EntryContent::Directory(names)
            }
        } else {
            EntryContent::Special(metadata.mode() & 0o170000)
        };
        entries.insert(path.to_owned(), SnapshotEntry { meta, content });
    }

    let mut entries = BTreeMap::new();
    visit(root, skip_children, &mut entries);
    entries
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MarkerFingerprint {
    meta: EntryMeta,
    file_type_bits: u32,
    link_target: Option<PathBuf>,
    bytes: Option<Vec<u8>>,
}

/// Explicit marker fingerprint: bytes, size, mode, mtime_ns, ctime_ns and
/// inode (atime intentionally excluded).
pub(crate) fn marker_fingerprint(path: &Path, include_bytes: bool) -> Option<MarkerFingerprint> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return None;
        }
        Err(error) => panic!("marker metadata for {path:?}: {error}"),
    };
    let file_type = metadata.file_type();
    let link_target = file_type
        .is_symlink()
        .then(|| fs::read_link(path).expect("marker symlink target"));
    let bytes =
        (include_bytes && file_type.is_file()).then(|| fs::read(path).expect("marker bytes"));
    Some(MarkerFingerprint {
        meta: entry_meta(&metadata),
        file_type_bits: metadata.mode() & 0o170000,
        link_target,
        bytes,
    })
}

pub(crate) fn assert_entry_absent(path: &Path) {
    match fs::symlink_metadata(path) {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) => {}
        Ok(_) => panic!("expected absent path {path:?}"),
        Err(error) => panic!("unexpected stat error for {path:?}: {error}"),
    }
}

pub(crate) fn assert_new_root_absent(base: &Path) {
    assert_entry_absent(&base.join("nekooffice"));
}

pub(crate) fn assert_legacy_root_absent(base: &Path) {
    assert_entry_absent(&base.join("dev.nekowite.app"));
}

/// Run one inspection while proving the full fixture tree, explicit marker
/// fingerprint (bytes/size/mode/times/inode), sentinel files and new-root
/// presence/absence are byte-identical before and after.
pub(crate) fn review_read_only(
    fixture: &Fixture,
    base: &Path,
    marker: &Path,
    new_root_present: bool,
    inspect: impl FnOnce() -> MigrationReviewOutcome,
) -> MigrationReviewOutcome {
    let tree_before = snapshot_tree(fixture.root());
    let marker_before = marker_fingerprint(marker, true);
    let outcome = inspect();
    let marker_after = marker_fingerprint(marker, true);
    let tree_after = snapshot_tree(fixture.root());
    assert_eq!(
        marker_after, marker_before,
        "read-only review changed marker bytes/metadata"
    );
    assert_eq!(
        tree_after, tree_before,
        "read-only review changed the fixture tree"
    );
    if new_root_present {
        assert!(
            fs::symlink_metadata(base.join("nekooffice"))
                .expect("new root still present")
                .file_type()
                .is_dir()
        );
    } else {
        assert_new_root_absent(base);
    }
    outcome
}

pub(crate) fn expect_matches(outcome: MigrationReviewOutcome) -> RecordedIntentSummary {
    match outcome {
        MigrationReviewOutcome::MatchesCurrent(summary) => summary,
        other => panic!("expected MatchesCurrent, got {other:?}"),
    }
}

pub(crate) fn expect_different(outcome: MigrationReviewOutcome) -> RecordedIntentSummary {
    match outcome {
        MigrationReviewOutcome::Different(summary) => summary,
        other => panic!("expected Different, got {other:?}"),
    }
}

pub(crate) fn review(binding: &PendingMigrationBinding) -> MigrationReviewOutcome {
    let port = LinuxMarkerSlotPort::new();
    inspect_pending_migration(binding, &port)
}

pub(crate) fn try_mkfifo(path: &Path) -> bool {
    match Command::new("mkfifo").arg(path).status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("blocked: mkfifo exited with {status} for fixture");
            false
        }
        Err(error) => {
            eprintln!("blocked: mkfifo tool unavailable: {error}");
            false
        }
    }
}

pub(crate) fn bind_unix_socket(dir: &Path, name: &str) -> Option<UnixListener> {
    if let Ok(handle) = fs::File::open(dir) {
        let via_fd = PathBuf::from(format!("/proc/self/fd/{}", handle.as_raw_fd())).join(name);
        if let Ok(listener) = UnixListener::bind(&via_fd) {
            return Some(listener);
        }
    }
    match UnixListener::bind(dir.join(name)) {
        Ok(listener) => Some(listener),
        Err(error) => {
            eprintln!("blocked: unix socket bind failed for fixture: {error}");
            None
        }
    }
}

pub(crate) fn effective_uid() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find(|line| line.starts_with("Uid:"))
        .and_then(|line| line.split_whitespace().nth(2))
        .and_then(|value| value.parse().ok())
}

pub(crate) fn sorted_names(path: &Path) -> Vec<OsString> {
    let mut names = fs::read_dir(path)
        .expect("read directory names")
        .map(|entry| entry.expect("directory entry").file_name())
        .collect::<Vec<_>>();
    names.sort();
    names
}

/// Byte contents of every regular file under `root`, used after permission
/// restoration to prove every sentinel/intent/marker byte stayed intact.
pub(crate) fn file_contents(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(path: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let metadata = fs::symlink_metadata(path).expect("contents metadata");
        if metadata.file_type().is_dir() {
            let mut children = fs::read_dir(path)
                .expect("contents directory")
                .map(|entry| entry.expect("contents entry").path())
                .collect::<Vec<_>>();
            children.sort();
            for child in children {
                visit(&child, out);
            }
        } else if metadata.file_type().is_file() {
            out.insert(path.to_owned(), fs::read(path).expect("contents bytes"));
        }
    }
    let mut out = BTreeMap::new();
    visit(root, &mut out);
    out
}

pub(crate) fn outcome_variant(outcome: &MigrationReviewOutcome) -> &'static str {
    match outcome {
        MigrationReviewOutcome::MatchesCurrent(_) => "MatchesCurrent",
        MigrationReviewOutcome::Different(_) => "Different",
        MigrationReviewOutcome::InvalidRecord => "InvalidRecord",
        MigrationReviewOutcome::MarkerAbsent => "MarkerAbsent",
        MigrationReviewOutcome::SlotBaseMissing => "SlotBaseMissing",
        MigrationReviewOutcome::SlotBaseNotDirectory => "SlotBaseNotDirectory",
        MigrationReviewOutcome::SlotUnsafePath => "SlotUnsafePath",
        MigrationReviewOutcome::SlotNotRegular => "SlotNotRegular",
        MigrationReviewOutcome::SlotOversized => "SlotOversized",
        MigrationReviewOutcome::SlotPermissionDenied => "SlotPermissionDenied",
        MigrationReviewOutcome::SlotUnsupported => "SlotUnsupported",
        MigrationReviewOutcome::SlotUnavailable => "SlotUnavailable",
        MigrationReviewOutcome::Malformed => "Malformed",
    }
}
