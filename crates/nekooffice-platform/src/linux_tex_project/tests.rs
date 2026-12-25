use super::mapping::{main_open, main_reresolve, main_root_open, snapshot_root_open};
use super::tree::{entry_boundary, truncation_priority};
use nekooffice_storage::tex_project::TexProjectTruncation;
use nekooffice_storage::tex_project::{TexProjectMainRefusal, TexProjectSnapshotRefusal};
use rustix::io::Errno;

#[test]
fn frozen_errno_mappings_cover_key_cases() {
    assert_eq!(
        snapshot_root_open(Errno::NOENT),
        TexProjectSnapshotRefusal::RootMissing
    );
    assert_eq!(
        snapshot_root_open(Errno::LOOP),
        TexProjectSnapshotRefusal::UnsafePath
    );
    assert_eq!(
        snapshot_root_open(Errno::NOSYS),
        TexProjectSnapshotRefusal::Unsupported
    );
    assert_eq!(
        snapshot_root_open(Errno::IO),
        TexProjectSnapshotRefusal::Unavailable
    );
    for errno in [Errno::NOENT, Errno::NOTDIR, Errno::LOOP] {
        assert_eq!(main_root_open(errno), TexProjectMainRefusal::RootChanged);
    }
    assert_eq!(
        main_root_open(Errno::PERM),
        TexProjectMainRefusal::PermissionDenied
    );
    for errno in [Errno::LOOP, Errno::XDEV] {
        assert_eq!(main_open(errno), TexProjectMainRefusal::MainUnsafe);
        assert_eq!(main_reresolve(errno), TexProjectMainRefusal::MainUnsafe);
    }
    for errno in [Errno::NOENT, Errno::NOTDIR] {
        assert_eq!(main_open(errno), TexProjectMainRefusal::MainMissing);
        assert_eq!(main_reresolve(errno), TexProjectMainRefusal::Changed);
    }
    assert_eq!(
        main_open(Errno::ISDIR),
        TexProjectMainRefusal::MainNotRegular
    );
    assert_eq!(main_open(Errno::NOSYS), TexProjectMainRefusal::Unsupported);
}

#[test]
fn tree_boundary_priority_is_frozen() {
    use TexProjectTruncation::*;
    assert_eq!(entry_boundary(10, 512, 0), Some(EntryLimit));
    assert_eq!(entry_boundary(256, 512, 0), Some(EntryLimit));
    assert_eq!(entry_boundary(256, 0, 0), Some(EntryNameTooLong));
    assert_eq!(entry_boundary(200, 0, 65_536), Some(TotalNameBytes));
    assert_eq!(entry_boundary(10, 0, 0), None);
    assert!(truncation_priority(EntryLimit) > truncation_priority(ScannedEntryLimit));
    assert!(truncation_priority(ScannedEntryLimit) > truncation_priority(EntryNameTooLong));
    assert!(truncation_priority(EntryNameTooLong) > truncation_priority(TotalNameBytes));
    assert!(truncation_priority(TotalNameBytes) > truncation_priority(DepthLimit));
}

#[cfg(test)]
mod faults {
    use super::super::LinuxTexProjectPort;
    use super::super::fault::{Fault, inject_action, inject_errno};
    use super::super::tree::{kind_from_mode, probe_scan};
    use nekooffice_storage::fresh_root::CancelFlag;
    use nekooffice_storage::tex_project::{
        TEX_PROJECT_MAX_MAIN_BYTES, TexProjectEntryKind, TexProjectMainOutcome,
        TexProjectMainRefusal, TexProjectMainRequest, TexProjectPort, TexProjectRelativePath,
        TexProjectRootPath, TexProjectSnapshotOutcome, TexProjectSnapshotRefusal,
        TexProjectSnapshotRequest,
    };
    use rustix::io::Errno;
    use std::ffi::OsString;
    use std::fs;
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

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
            let root = base.join(format!("nko-tex-unit-{name}-{}-{id}", std::process::id()));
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
            let _ = fs::set_permissions(&self.root, fs::Permissions::from_mode(0o700));
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn project(name: &str) -> Fixture {
        let f = Fixture::new(name);
        f.write(
            "nekooffice.toml",
            b"schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n",
        );
        f.write("main.tex", b"body");
        f
    }
    fn root(f: &Fixture) -> TexProjectRootPath {
        TexProjectRootPath::new(f.root.as_os_str().to_os_string()).unwrap()
    }
    fn snap(
        port: &LinuxTexProjectPort,
        f: &Fixture,
    ) -> nekooffice_storage::tex_project::TexProjectSnapshot {
        let req = TexProjectSnapshotRequest::new(root(f), 1).unwrap();
        match port.read_snapshot(&req, &CancelFlag::new()) {
            TexProjectSnapshotOutcome::Snapshot(s) => s,
            other => panic!("snapshot: {other:?}"),
        }
    }
    fn main_req(
        snapshot: &nekooffice_storage::tex_project::TexProjectSnapshot,
        f: &Fixture,
    ) -> TexProjectMainRequest {
        let rel = TexProjectRelativePath::new_tex("main.tex").unwrap();
        let node = match snapshot.tree().lookup(&rel) {
            nekooffice_storage::tex_project::TexProjectLookup::Found(node) => node,
            other => panic!("lookup {other:?}"),
        };
        TexProjectMainRequest::new(
            root(f),
            snapshot.root_identity(),
            rel,
            node.size_bytes().unwrap(),
            node.signature().unwrap().clone(),
            1,
        )
        .unwrap()
    }

    #[test]
    fn openat2_unsupported_and_root_fstat_failures_are_unavailable() {
        let f = project("unsupported");
        let port = LinuxTexProjectPort::new();
        let req = TexProjectSnapshotRequest::new(root(&f), 1).unwrap();
        {
            let _g = inject_errno(Fault::RootOpen, Errno::NOSYS);
            assert_eq!(
                port.read_snapshot(&req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unsupported)
            );
        }
        assert!(matches!(
            port.read_snapshot(&req, &CancelFlag::new()),
            TexProjectSnapshotOutcome::Snapshot(_)
        ));
        {
            let _g = inject_errno(Fault::RootFstatStart, Errno::IO);
            assert_eq!(
                port.read_snapshot(&req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unavailable)
            );
        }
        {
            let _g = inject_errno(Fault::RootFstatEnd, Errno::IO);
            assert_eq!(
                port.read_snapshot(&req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unavailable)
            );
        }
        let snapshot = snap(&port, &f);
        let request = main_req(&snapshot, &f);
        {
            let _g = inject_errno(Fault::MainRootOpen, Errno::NOSYS);
            assert_eq!(
                port.read_main(&request, &CancelFlag::new()),
                TexProjectMainOutcome::Refused(TexProjectMainRefusal::Unsupported)
            );
        }
        {
            let _g = inject_errno(Fault::MainRootFstatStart, Errno::IO);
            assert_eq!(
                port.read_main(&request, &CancelFlag::new()),
                TexProjectMainOutcome::Refused(TexProjectMainRefusal::Unavailable)
            );
        }
        {
            let _g = inject_errno(Fault::MainRootFstatEnd, Errno::IO);
            assert_eq!(
                port.read_main(&request, &CancelFlag::new()),
                TexProjectMainOutcome::Refused(TexProjectMainRefusal::Unavailable)
            );
        }
    }

    #[test]
    fn config_stat_fstat_failures_and_read_races() {
        let f = project("config-fault");
        let port = LinuxTexProjectPort::new();
        let req = TexProjectSnapshotRequest::new(root(&f), 1).unwrap();
        for (point, expected) in [
            (Fault::ConfigStatat, TexProjectSnapshotRefusal::Unavailable),
            (
                Fault::ConfigFstatStart,
                TexProjectSnapshotRefusal::Unavailable,
            ),
            (
                Fault::ConfigFstatEnd,
                TexProjectSnapshotRefusal::Unavailable,
            ),
            (
                Fault::ConfigPostStatat,
                TexProjectSnapshotRefusal::Unavailable,
            ),
            (Fault::ConfigOpen, TexProjectSnapshotRefusal::Unavailable),
        ] {
            let _g = inject_errno(point, Errno::IO);
            assert_eq!(
                port.read_snapshot(&req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(expected),
                "{point:?}"
            );
        }
        let path = f.path("nekooffice.toml");
        {
            let path = path.clone();
            let _g = inject_action(Fault::ConfigBeforeRead, move || {
                fs::write(&path, vec![b'a'; 65_537]).unwrap();
            });
            assert_eq!(
                port.read_snapshot(&req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Changed)
            );
        }
        f.write(
            "nekooffice.toml",
            b"schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n",
        );
        {
            let path = path.clone();
            let _g = inject_action(Fault::ConfigAfterRead, move || {
                let replacement = path.with_extension("new");
                fs::write(
                    &replacement,
                    b"schema = 1\nmain = \"main.tex\"\nprovider = \"auto\"\n",
                )
                .unwrap();
                fs::rename(&replacement, &path).unwrap();
            });
            assert_eq!(
                port.read_snapshot(&req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Changed)
            );
        }
        f.write(
            "nekooffice.toml",
            b"schema = 1\nmain = \"main.tex\"\nprovider = \"embedded-tectonic\"\n",
        );
        {
            let path = path.clone();
            let _g = inject_action(Fault::ConfigBeforePostStatat, move || {
                fs::remove_file(&path).unwrap();
                symlink("missing.toml", &path).unwrap();
            });
            assert_eq!(
                port.read_snapshot(&req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unsafe)
            );
        }
    }

    #[test]
    fn tree_stat_open_fstat_failures_scan_limits_and_special_kinds() {
        let f = project("tree-fault");
        let port = LinuxTexProjectPort::new();
        f.write("dir/child.tex", b"x");
        let req = TexProjectSnapshotRequest::new(root(&f), 1).unwrap();
        for (point, expected) in [
            (Fault::TreeStat, TexProjectSnapshotRefusal::Unavailable),
            (Fault::TreeDirOpen, TexProjectSnapshotRefusal::Unavailable),
            (Fault::TreeDirFstat, TexProjectSnapshotRefusal::Unavailable),
        ] {
            let _g = inject_errno(point, Errno::IO);
            assert_eq!(
                port.read_snapshot(&req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(expected),
                "{point:?}"
            );
        }
        {
            let _g = inject_errno(Fault::TreeDirOpen, Errno::LOOP);
            assert_eq!(
                port.read_snapshot(&req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Unsafe)
            );
        }
        let race = Fixture::new("tree-race");
        fs::create_dir(race.path("dir")).unwrap();
        let race_req = TexProjectSnapshotRequest::new(root(&race), 1).unwrap();
        let dir = race.path("dir");
        {
            let _g = inject_action(Fault::TreeAfterStat, move || {
                fs::remove_dir_all(&dir).unwrap();
                symlink("missing-dir", &dir).unwrap();
            });
            assert!(matches!(
                port.read_snapshot(&race_req, &CancelFlag::new()),
                TexProjectSnapshotOutcome::Refused(
                    TexProjectSnapshotRefusal::Unsafe | TexProjectSnapshotRefusal::Changed
                )
            ));
        }

        let special = project("special");
        rustix::fs::mkfifoat(
            rustix::fs::CWD,
            special.path("fifo").as_os_str(),
            rustix::fs::Mode::RWXU,
        )
        .unwrap();
        let non_utf8 = OsString::from_vec(vec![0xFF, b'n']);
        fs::write(special.root.join(&non_utf8), b"x").unwrap();
        let snap = snap(&port, &special);
        let entries = snap.tree().entries();
        let fifo = entries
            .iter()
            .find(|n| n.name().as_os_str() == "fifo")
            .unwrap();
        assert_eq!(fifo.kind(), TexProjectEntryKind::Fifo);
        let raw = entries
            .iter()
            .find(|n| n.name().as_os_str().as_encoded_bytes() == [0xFF, b'n'])
            .unwrap();
        assert_eq!(raw.kind(), TexProjectEntryKind::RegularFile);
        assert!(raw.name().escaped_display().contains("\\xFF"));
        assert_eq!(kind_from_mode(0o010000), TexProjectEntryKind::Fifo);
        assert_eq!(kind_from_mode(0o140000), TexProjectEntryKind::Socket);
        assert_eq!(kind_from_mode(0o060000), TexProjectEntryKind::BlockDevice);
        assert_eq!(
            kind_from_mode(0o020000),
            TexProjectEntryKind::CharacterDevice
        );
        assert_eq!(kind_from_mode(0o170000), TexProjectEntryKind::Unknown);

        let scan = Fixture::new("scan");
        for i in 0..4097 {
            let name = OsString::from_vec(format!("f{i:04}").into_bytes());
            fs::write(scan.root.join(name), b"x").unwrap();
        }
        let (names, scanned, exceeded) = probe_scan(scan.root.as_os_str()).unwrap();
        assert_eq!(names, 4096);
        assert_eq!(scanned, 4097);
        assert!(exceeded);
    }

    #[test]
    fn main_faults_growth_nlink_mode_and_reresolve_symlink() {
        let f = project("main-fault");
        let port = LinuxTexProjectPort::new();
        let snapshot = snap(&port, &f);
        let request = main_req(&snapshot, &f);

        {
            let _g = inject_errno(Fault::MainFstatStart, Errno::IO);
            assert_eq!(
                port.read_main(&request, &CancelFlag::new()),
                TexProjectMainOutcome::Refused(TexProjectMainRefusal::Unavailable)
            );
        }
        {
            let path = f.path("main.tex");
            let _g = inject_action(Fault::MainBeforeRead, move || {
                fs::write(&path, b"grown-body").unwrap();
            });
            assert_eq!(
                port.read_main(&request, &CancelFlag::new()),
                TexProjectMainOutcome::Refused(TexProjectMainRefusal::Changed)
            );
        }
        // restore fixture content
        f.write("main.tex", b"body");
        let snapshot = snap(&port, &f);
        let request = main_req(&snapshot, &f);
        {
            let path = f.path("main.tex");
            let hard = f.path("main-hard");
            let _g = inject_action(Fault::MainBeforeRead, move || {
                fs::hard_link(&path, &hard).unwrap();
            });
            assert_eq!(
                port.read_main(&request, &CancelFlag::new()),
                TexProjectMainOutcome::Refused(TexProjectMainRefusal::Changed)
            );
        }
        let _ = fs::remove_file(f.path("main-hard"));
        let snapshot = snap(&port, &f);
        let request = main_req(&snapshot, &f);
        {
            let root_path = f.root.clone();
            let _g = inject_action(Fault::MainBeforeRead, move || {
                fs::set_permissions(&root_path, fs::Permissions::from_mode(0o755)).unwrap();
            });
            assert_eq!(
                port.read_main(&request, &CancelFlag::new()),
                TexProjectMainOutcome::Refused(TexProjectMainRefusal::Changed)
            );
            let _ = fs::set_permissions(&f.root, fs::Permissions::from_mode(0o700));
        }
        let snapshot = snap(&port, &f);
        let request = main_req(&snapshot, &f);
        {
            let path = f.path("main.tex");
            let other = f.path("other.tex");
            let target = other.clone();
            f.write("other.tex", b"body");
            let _g = inject_action(Fault::MainBeforeReresolve, move || {
                fs::remove_file(&path).unwrap();
                symlink(&target, &path).unwrap();
            });
            assert_eq!(
                port.read_main(&request, &CancelFlag::new()),
                TexProjectMainOutcome::Refused(TexProjectMainRefusal::MainUnsafe)
            );
        }
    }

    #[test]
    fn per_operation_cancel_and_permissions_and_exact_eight_mib() {
        let f = project("cancel-ops");
        let port = LinuxTexProjectPort::new();
        let req = TexProjectSnapshotRequest::new(root(&f), 1).unwrap();
        for point in [
            Fault::RootAfterOpen,
            Fault::RootFstatStart,
            Fault::RootFstatEnd,
            Fault::ConfigAfterOpen,
            Fault::ConfigFstatStart,
            Fault::ConfigAfterRead,
            Fault::ConfigFstatEnd,
            Fault::ConfigPostStatat,
            Fault::TreeBeforeEntry,
        ] {
            let cancel = CancelFlag::new();
            let trigger = cancel.clone();
            let _g = inject_action(point, move || trigger.cancel());
            assert_eq!(
                port.read_snapshot(&req, &cancel),
                TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::Cancelled),
                "{point:?}"
            );
        }
        let snapshot = snap(&port, &f);
        let request = main_req(&snapshot, &f);
        for point in [
            Fault::MainRootAfterOpen,
            Fault::MainRootFstatStart,
            Fault::MainAfterOpen,
            Fault::MainFstatStart,
            Fault::MainBeforeRead,
            Fault::MainFstatEnd,
            Fault::MainBeforeReresolve,
            Fault::MainReresolve,
            Fault::MainReresolveFstat,
            Fault::MainRootFstatEnd,
        ] {
            let cancel = CancelFlag::new();
            let trigger = cancel.clone();
            let _g = inject_action(point, move || trigger.cancel());
            assert_eq!(
                port.read_main(&request, &cancel),
                TexProjectMainOutcome::Refused(TexProjectMainRefusal::Cancelled),
                "{point:?}"
            );
        }

        let perm = project("perm");
        let port = LinuxTexProjectPort::new();
        fs::set_permissions(
            perm.path("nekooffice.toml"),
            fs::Permissions::from_mode(0o000),
        )
        .unwrap();
        let req = TexProjectSnapshotRequest::new(root(&perm), 1).unwrap();
        let outcome = port.read_snapshot(&req, &CancelFlag::new());
        assert_eq!(
            outcome,
            TexProjectSnapshotOutcome::Refused(TexProjectSnapshotRefusal::PermissionDenied)
        );
        fs::set_permissions(
            perm.path("nekooffice.toml"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        let snapshot = snap(&port, &perm);
        let request = main_req(&snapshot, &perm);
        fs::set_permissions(perm.path("main.tex"), fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(
            port.read_main(&request, &CancelFlag::new()),
            TexProjectMainOutcome::Refused(TexProjectMainRefusal::PermissionDenied)
        );
        fs::set_permissions(perm.path("main.tex"), fs::Permissions::from_mode(0o600)).unwrap();

        let exact = project("exact");
        fs::write(
            exact.path("main.tex"),
            vec![b'a'; TEX_PROJECT_MAX_MAIN_BYTES],
        )
        .unwrap();
        let snapshot = snap(&port, &exact);
        let request = main_req(&snapshot, &exact);
        match port.read_main(&request, &CancelFlag::new()) {
            TexProjectMainOutcome::Main(bytes) => {
                assert_eq!(bytes.bytes().len(), TEX_PROJECT_MAX_MAIN_BYTES)
            }
            other => panic!("exact 8 MiB: {other:?}"),
        }
    }
}
