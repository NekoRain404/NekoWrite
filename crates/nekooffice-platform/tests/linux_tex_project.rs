#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_platform::tex_project::{
    TEX_PROJECT_MAX_MAIN_BYTES, TexProjectConfigRead, TexProjectEntryKind, TexProjectFileSignature,
    TexProjectLookup, TexProjectMainOutcome, TexProjectMainRefusal, TexProjectMainRequest,
    TexProjectPort, TexProjectRelativePath, TexProjectRootPath, TexProjectSnapshot,
    TexProjectSnapshotOutcome, TexProjectSnapshotRefusal, TexProjectSnapshotRequest,
    TexProjectTruncation,
};
use nekooffice_platform::{
    CancelFlag, ExistingFileCheckOutcome, ExistingFileCheckPort, ExistingFileCheckRequest,
    LinuxExistingFilePort, LinuxTexProjectPort, SelectedFileTarget,
};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let id = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = base.join(format!(
            "nko-tex-project-{name}-{}-{id}",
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
        if let Some(parent) = self.path(rel).parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(self.path(rel), bytes).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        let _ = fs::set_permissions(&self.root, fs::Permissions::from_mode(0o700));
    }
}

#[derive(Debug, PartialEq, Eq)]
struct DigestEntry {
    path: std::path::PathBuf,
    kind: u8,
    len: u64,
    ino: u64,
    mode: u32,
    uid: u32,
    gid: u32,
    nlink: u64,
    mtime: i64,
    ctime: i64,
    data: Vec<u8>,
}

fn tree_digest(root: &std::path::Path) -> Vec<DigestEntry> {
    use std::os::unix::fs::MetadataExt;

    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<DigestEntry>) {
        let mut entries: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).unwrap();
            let kind = if meta.file_type().is_dir() {
                b'd'
            } else if meta.file_type().is_symlink() {
                b'l'
            } else {
                b'f'
            };
            let data = if kind == b'f' {
                fs::read(&path).unwrap()
            } else if kind == b'l' {
                fs::read_link(&path)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec()
            } else {
                Vec::new()
            };
            out.push(DigestEntry {
                path: path.strip_prefix(root).unwrap().to_path_buf(),
                kind,
                len: meta.len(),
                ino: meta.ino(),
                mode: meta.mode(),
                uid: meta.uid(),
                gid: meta.gid(),
                nlink: meta.nlink(),
                mtime: meta.mtime(),
                ctime: meta.ctime(),
                data,
            });
            if kind == b'd' {
                walk(root, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

fn config_for(main: &str) -> String {
    format!(
        "schema = 1\nmain = \"{main}\"\nprovider = \"embedded-tectonic\"\noutput = \"main.pdf\"\n"
    )
}

fn project(name: &str) -> Fixture {
    let fixture = Fixture::new(name);
    fixture.write("nekooffice.toml", config_for("main.tex").as_bytes());
    fixture.write("main.tex", b"\\documentclass{article}\n");
    fixture.write("chapters/ch1.tex", b"\\section{One}\n");
    fixture.write("figures/plot.pdf", b"pdf");
    fixture.write("refs.bib", b"@book{x}");
    fixture.write(".nekooffice/marker", b"hidden");
    fixture.write(".github/workflow.yml", b"on: push");
    fixture.write("targets/keep.txt", b"keep");
    fixture.write(".git2/keep.txt", b"keep");
    fixture.write(".NEKO/keep.txt", b"keep");
    fixture.write(".git/config", b"hidden");
    fixture.write("node_modules/x.js", b"hidden");
    fixture.write("target/debug.txt", b"hidden");
    fixture
}

fn root_path(fixture: &Fixture) -> TexProjectRootPath {
    TexProjectRootPath::new(fixture.root.as_os_str().to_os_string()).unwrap()
}

fn snapshot(port: &LinuxTexProjectPort, fixture: &Fixture) -> TexProjectSnapshot {
    let request = TexProjectSnapshotRequest::new(root_path(fixture), 1).unwrap();
    match port.read_snapshot(&request, &CancelFlag::new()) {
        TexProjectSnapshotOutcome::Snapshot(snapshot) => snapshot,
        other => panic!("expected snapshot, got {other:?}"),
    }
}

fn snapshot_refusal(
    port: &LinuxTexProjectPort,
    root: &TexProjectRootPath,
) -> TexProjectSnapshotRefusal {
    let request = TexProjectSnapshotRequest::new(root.clone(), 1).unwrap();
    match port.read_snapshot(&request, &CancelFlag::new()) {
        TexProjectSnapshotOutcome::Refused(refusal) => refusal,
        other => panic!("expected refusal, got {other:?}"),
    }
}

fn main_request(
    snapshot: &TexProjectSnapshot,
    root: &TexProjectRootPath,
    rel: &str,
) -> TexProjectMainRequest {
    let relative = TexProjectRelativePath::new_tex(rel).unwrap();
    match snapshot.tree().lookup(&relative) {
        TexProjectLookup::Found(node) => TexProjectMainRequest::new(
            root.clone(),
            snapshot.root_identity(),
            relative,
            node.size_bytes().unwrap(),
            node.signature().unwrap().clone(),
            1,
        )
        .unwrap(),
        other => panic!("main lookup failed: {other:?}"),
    }
}

#[test]
fn snapshot_reads_config_tree_exclusions_and_main_without_writes() {
    let fixture = project("happy");
    let before = fs::metadata(&fixture.root).unwrap();
    let before_tree = tree_digest(&fixture.root);
    let port = LinuxTexProjectPort::new();
    let snapshot = snapshot(&port, &fixture);
    let tree = snapshot.tree();
    assert_eq!(tree.entry_count(), 15);
    match snapshot.config() {
        TexProjectConfigRead::Present(bytes) => {
            assert_eq!(bytes.bytes(), config_for("main.tex").as_bytes())
        }
        other => panic!("expected config, got {other:?}"),
    }
    let names: Vec<String> = tree
        .entries()
        .iter()
        .map(|node| node.name().escaped_display())
        .collect();
    assert_eq!(
        names,
        vec![
            ".NEKO".to_owned(),
            ".git2".to_owned(),
            ".github".to_owned(),
            "chapters".to_owned(),
            "figures".to_owned(),
            "main.tex".to_owned(),
            "nekooffice.toml".to_owned(),
            "refs.bib".to_owned(),
            "targets".to_owned(),
        ]
    );
    assert!(!names.iter().any(|name| name == ".nekooffice"
        || name == ".git"
        || name == "node_modules"
        || name == "target"));
    let root = root_path(&fixture);
    let request = main_request(&snapshot, &root, "main.tex");
    match port.read_main(&request, &CancelFlag::new()) {
        TexProjectMainOutcome::Main(file) => {
            assert_eq!(file.bytes(), b"\\documentclass{article}\n")
        }
        other => panic!("expected main, got {other:?}"),
    }
    let after = fs::metadata(&fixture.root).unwrap();
    assert_eq!(before.ino(), after.ino());
    assert_eq!(before.mtime(), after.mtime());
    assert_eq!(tree_digest(&fixture.root), before_tree);
}

#[test]
fn config_missing_large_unsafe_and_exact_limit() {
    let fixture = Fixture::new("config");
    let port = LinuxTexProjectPort::new();
    let snap = snapshot(&port, &fixture);
    assert_eq!(snap.config(), &TexProjectConfigRead::Absent);

    fixture.write("nekooffice.toml", &vec![b'a'; 65_536]);
    let snap = snapshot(&port, &fixture);
    assert!(
        matches!(snap.config(), TexProjectConfigRead::Present(bytes) if bytes.bytes().len() == 65_536)
    );

    fixture.write("nekooffice.toml", &vec![b'a'; 65_537]);
    let before_tree = tree_digest(&fixture.root);
    assert_eq!(
        snapshot_refusal(&port, &root_path(&fixture)),
        TexProjectSnapshotRefusal::ConfigTooLarge
    );
    assert_eq!(tree_digest(&fixture.root), before_tree);

    fs::remove_file(fixture.path("nekooffice.toml")).unwrap();
    fs::create_dir(fixture.path("nekooffice.toml")).unwrap();
    assert_eq!(
        snapshot_refusal(&port, &root_path(&fixture)),
        TexProjectSnapshotRefusal::Unsafe
    );
    fs::remove_dir(fixture.path("nekooffice.toml")).unwrap();
    fixture.write("nekooffice.toml", b"schema = 1\n");
    fs::remove_file(fixture.path("nekooffice.toml")).unwrap();
    symlink("missing.toml", fixture.path("nekooffice.toml")).unwrap();
    assert_eq!(
        snapshot_refusal(&port, &root_path(&fixture)),
        TexProjectSnapshotRefusal::Unsafe
    );
}

#[test]
fn root_refusals_and_main_root_errors_map_exactly() {
    let fixture = project("root");
    let port = LinuxTexProjectPort::new();
    let missing =
        TexProjectRootPath::new(fixture.path("missing").as_os_str().to_os_string()).unwrap();
    assert_eq!(
        snapshot_refusal(&port, &missing),
        TexProjectSnapshotRefusal::RootMissing
    );
    fs::write(fixture.path("notdir"), b"x").unwrap();
    let notdir =
        TexProjectRootPath::new(fixture.path("notdir").as_os_str().to_os_string()).unwrap();
    assert_eq!(
        snapshot_refusal(&port, &notdir),
        TexProjectSnapshotRefusal::RootNotDirectory
    );
    symlink(&fixture.root, fixture.path("link-root")).unwrap();
    let link =
        TexProjectRootPath::new(fixture.path("link-root").as_os_str().to_os_string()).unwrap();
    assert_eq!(
        snapshot_refusal(&port, &link),
        TexProjectSnapshotRefusal::UnsafePath
    );

    let snap = snapshot(&port, &fixture);
    let root = root_path(&fixture);
    let request = main_request(&snap, &root, "main.tex");
    let original = fixture.root.with_file_name(format!(
        "{}.moved",
        fixture.root.file_name().unwrap().to_string_lossy()
    ));
    let _ = fs::remove_dir_all(&original);
    fs::rename(&fixture.root, &original).unwrap();
    assert_eq!(
        port.read_main(&request, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::RootChanged)
    );
    fs::write(&fixture.root, b"file").unwrap();
    assert_eq!(
        port.read_main(&request, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::RootChanged)
    );
    fs::remove_file(&fixture.root).unwrap();
    symlink(&original, &fixture.root).unwrap();
    assert_eq!(
        port.read_main(&request, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::RootChanged)
    );
    fs::remove_file(&fixture.root).unwrap();
    fs::rename(&original, &fixture.root).unwrap();
    let _ = fs::remove_file(fixture.path("link-root"));
}

#[test]
fn main_symlink_missing_directory_and_same_size_replacement() {
    let fixture = project("main-races");
    let port = LinuxTexProjectPort::new();
    let root = root_path(&fixture);
    let snap = snapshot(&port, &fixture);
    let request = main_request(&snap, &root, "main.tex");

    // Same-size replacement through rename changes identity/signature.
    fixture.write("replacement.tex", b"\\documentclass{article}\n");
    fs::rename(fixture.path("replacement.tex"), fixture.path("main.tex")).unwrap();
    assert_eq!(
        port.read_main(&request, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::Changed)
    );

    // Size growth below the 8 MiB limit is still Changed.
    let fixture = project("main-grow");
    let root = root_path(&fixture);
    fs::write(fixture.path("main.tex"), vec![b'a'; 4096]).unwrap();
    let snap = snapshot(&port, &fixture);
    let request = main_request(&snap, &root, "main.tex");
    fs::write(fixture.path("main.tex"), vec![b'a'; 5000]).unwrap();
    assert_eq!(
        port.read_main(&request, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::Changed)
    );

    // Expected/actual above 8 MiB map to MainTooLarge before mismatch comparison.
    let fixture = project("main-large");
    let root = root_path(&fixture);
    fs::write(
        fixture.path("main.tex"),
        vec![b'a'; TEX_PROJECT_MAX_MAIN_BYTES + 1],
    )
    .unwrap();
    let snap = snapshot(&port, &fixture);
    let request = main_request(&snap, &root, "main.tex");
    assert_eq!(
        port.read_main(&request, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::MainTooLarge)
    );
    let rel = TexProjectRelativePath::new_tex("main.tex").unwrap();
    let oversized_expected = TexProjectMainRequest::new(
        root.clone(),
        snap.root_identity(),
        rel,
        TEX_PROJECT_MAX_MAIN_BYTES as u64 + 1,
        TexProjectFileSignature::new("sig").unwrap(),
        1,
    )
    .unwrap();
    assert_eq!(
        port.read_main(&oversized_expected, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::MainTooLarge)
    );

    let fixture = project("symlinks");
    let port = LinuxTexProjectPort::new();
    let root = root_path(&fixture);
    fs::create_dir_all(fixture.path("real")).unwrap();
    fs::write(fixture.path("real/main.tex"), b"x").unwrap();
    symlink("real", fixture.path("linkdir")).unwrap();
    let snap = snapshot(&port, &fixture);
    let req = main_request(&snap, &root, "main.tex");
    fs::remove_file(fixture.path("main.tex")).unwrap();
    symlink("real/main.tex", fixture.path("main.tex")).unwrap();
    assert_eq!(
        port.read_main(&req, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::MainUnsafe)
    );
    fixture.write("real/main.tex", b"x");
    let dangling = TexProjectRelativePath::new_tex("linkdir/main.tex").unwrap();
    let dangling_req = TexProjectMainRequest::new(
        root.clone(),
        snap.root_identity(),
        dangling,
        1,
        TexProjectFileSignature::new("sig").unwrap(),
        1,
    )
    .unwrap();
    assert_eq!(
        port.read_main(&dangling_req, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::MainUnsafe)
    );
    fs::remove_file(fixture.path("linkdir")).unwrap();
    symlink("missing", fixture.path("linkdir")).unwrap();
    assert_eq!(
        port.read_main(&dangling_req, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::MainUnsafe)
    );
    // Intermediate ordinary file -> MainMissing.
    let fixture = project("intermediate-file");
    let root = root_path(&fixture);
    fs::write(fixture.path("blocker"), b"x").unwrap();
    let snap = snapshot(&port, &fixture);
    let rel = TexProjectRelativePath::new_tex("blocker/main.tex").unwrap();
    let req = TexProjectMainRequest::new(
        root,
        snap.root_identity(),
        rel,
        1,
        TexProjectFileSignature::new("sig").unwrap(),
        1,
    )
    .unwrap();
    assert_eq!(
        port.read_main(&req, &CancelFlag::new()),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::MainMissing)
    );
}

#[test]
fn tree_limits_exclusions_and_symlinks() {
    let fixture = Fixture::new("limits");
    for i in 0..513 {
        fixture.write(&format!("files/f{i:04}.txt"), b"x");
    }
    let port = LinuxTexProjectPort::new();
    let snap = snapshot(&port, &fixture);
    assert_eq!(snap.tree().entry_count(), 512);
    assert_eq!(
        snap.tree().truncated(),
        Some(TexProjectTruncation::EntryLimit)
    );

    let fixture = Fixture::new("names");
    for i in 0..400 {
        fixture.write(&format!("{}-{i}.txt", "n".repeat(200)), b"x");
    }
    let snap = snapshot(&port, &fixture);
    assert_eq!(
        snap.tree().truncated(),
        Some(TexProjectTruncation::TotalNameBytes)
    );
    assert!(snap.tree().entry_count() < 400);

    let fixture = project("symlink-tree");
    symlink("main.tex", fixture.path("link.tex")).unwrap();
    let snap = snapshot(&port, &fixture);
    let link = snap
        .tree()
        .entries()
        .iter()
        .find(|node| node.name().escaped_display() == "link.tex")
        .unwrap();
    assert_eq!(link.kind(), TexProjectEntryKind::Symlink);
    assert_eq!(link.size_bytes(), None);

    let fixture = project("depth");
    let mut path = String::new();
    for d in 0..8 {
        path.push_str(&format!("d{d}/"));
    }
    fixture.write(&format!("{path}deep.txt"), b"x");
    fixture.write(&format!("{path}d9/deeper.txt"), b"x");
    let snap = snapshot(&port, &fixture);
    assert_eq!(
        snap.tree().truncated(),
        Some(TexProjectTruncation::DepthLimit)
    );
    assert_eq!(snap.tree().max_depth(), 8);
}

#[test]
fn cancel_before_operations_and_default_unavailable() {
    let fixture = project("cancel");
    let before_tree = tree_digest(&fixture.root);
    let port = LinuxTexProjectPort::new();
    let request = TexProjectSnapshotRequest::new(root_path(&fixture), 1).unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(
        port.read_snapshot(&request, &cancel),
        TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Cancelled)
    );
    let snapshot = snapshot(&port, &fixture);
    let main = main_request(&snapshot, &root_path(&fixture), "main.tex");
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(
        port.read_main(&main, &cancel),
        TexProjectMainOutcome::Refused(TexProjectMainRefusal::Cancelled)
    );
    assert_eq!(tree_digest(&fixture.root), before_tree);
}

#[test]
fn nested_main_baseline_matches_existing_check_and_debug_is_redacted() {
    let fixture = project("nested-main");
    fixture.write(
        "nekooffice.toml",
        config_for("chapters/main.tex").as_bytes(),
    );
    let raw = b"\xEF\xBB\xBF\\unknowncommand{secret}\r\nline\rlast";
    fixture.write("chapters/main.tex", raw);
    let port = LinuxTexProjectPort::new();
    let snapshot = snapshot(&port, &fixture);
    let root = root_path(&fixture);
    let request = main_request(&snapshot, &root, "chapters/main.tex");
    let file = match port.read_main(&request, &CancelFlag::new()) {
        TexProjectMainOutcome::Main(file) => file,
        other => panic!("expected nested main, got {other:?}"),
    };
    assert_eq!(file.bytes(), raw);
    let debug = format!("{file:?}");
    assert!(!debug.contains("unknowncommand"));
    assert!(!debug.contains("secret"));
    assert!(debug.contains("bytes_len="));
    let target =
        SelectedFileTarget::new_tex(fixture.path("chapters/main.tex").into_os_string()).unwrap();
    let check = ExistingFileCheckRequest::new(target, file.baseline().clone(), 1).unwrap();
    assert_eq!(
        LinuxExistingFilePort::new().check_existing(&check, &CancelFlag::new()),
        ExistingFileCheckOutcome::MatchesBaseline
    );
}

#[test]
fn non_utf8_project_root_reads_main_and_matches_existing_baseline() {
    let fixture = project("non-utf8-root");
    let raw_root = fixture
        .root
        .join(std::ffi::OsString::from_vec(b"pr\xFFoj".to_vec()));
    fs::create_dir(&raw_root).unwrap();
    fs::set_permissions(&raw_root, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(
        raw_root.join("nekooffice.toml"),
        config_for("main.tex").as_bytes(),
    )
    .unwrap();
    let raw = b"\\section{raw}\r\n";
    fs::write(raw_root.join("main.tex"), raw).unwrap();
    let root = TexProjectRootPath::new(raw_root.as_os_str().to_os_string()).unwrap();
    let port = LinuxTexProjectPort::new();
    let request = TexProjectSnapshotRequest::new(root.clone(), 1).unwrap();
    let snapshot = match port.read_snapshot(&request, &CancelFlag::new()) {
        TexProjectSnapshotOutcome::Snapshot(snapshot) => snapshot,
        other => panic!("expected snapshot, got {other:?}"),
    };
    let relative = TexProjectRelativePath::new_tex("main.tex").unwrap();
    let node = match snapshot.tree().lookup(&relative) {
        TexProjectLookup::Found(node) => node,
        other => panic!("main lookup failed: {other:?}"),
    };
    let main = TexProjectMainRequest::new(
        root,
        snapshot.root_identity(),
        relative,
        node.size_bytes().unwrap(),
        node.signature().unwrap().clone(),
        1,
    )
    .unwrap();
    let file = match port.read_main(&main, &CancelFlag::new()) {
        TexProjectMainOutcome::Main(file) => file,
        other => panic!("expected main, got {other:?}"),
    };
    assert_eq!(file.bytes(), raw);
    let target = SelectedFileTarget::new_tex(raw_root.join("main.tex").into_os_string()).unwrap();
    let check = ExistingFileCheckRequest::new(target, file.baseline().clone(), 1).unwrap();
    assert_eq!(
        LinuxExistingFilePort::new().check_existing(&check, &CancelFlag::new()),
        ExistingFileCheckOutcome::MatchesBaseline
    );
}

#[test]
fn nested_non_main_member_read_and_baseline_check_work() {
    let fixture = project("nested-member");
    let raw = b"\\section{Member}\r\n";
    fixture.write("chapters/nested/extra.tex", raw);
    fixture.write("chapters/Upper.TEX", b"UPPER");
    let port = LinuxTexProjectPort::new();
    let snapshot = snapshot(&port, &fixture);
    let root = root_path(&fixture);
    for (rel, bytes) in [
        ("chapters/nested/extra.tex", raw.as_slice()),
        ("chapters/Upper.TEX", b"UPPER".as_slice()),
    ] {
        let request = main_request(&snapshot, &root, rel);
        let file = match port.read_main(&request, &CancelFlag::new()) {
            TexProjectMainOutcome::Main(file) => file,
            other => panic!("expected member {rel}, got {other:?}"),
        };
        assert_eq!(file.bytes(), bytes);
        let target = SelectedFileTarget::new_tex(fixture.path(rel).into_os_string()).unwrap();
        let check = ExistingFileCheckRequest::new(target, file.baseline().clone(), 1).unwrap();
        assert_eq!(
            LinuxExistingFilePort::new().check_existing(&check, &CancelFlag::new()),
            ExistingFileCheckOutcome::MatchesBaseline,
            "{rel}"
        );
    }
}
