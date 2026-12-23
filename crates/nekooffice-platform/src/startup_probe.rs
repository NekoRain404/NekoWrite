//! Linux read-only startup root probe. It calls `symlink_metadata` on the
//! exact candidate path and reports only absent / present-unverified / failed;
//! it never creates, writes, follows symlinks or inspects ancestors.

use std::fs;
use std::io;

use nekooffice_storage::root_probe::{CandidateRoot, RootPresence, RootProbe, RootProbeError};

#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxRootProbe;

impl RootProbe for LinuxRootProbe {
    /// Any `symlink_metadata` success (directory, file, symlink including a
    /// dangling one, FIFO, socket or device) is `present-unverified`: this is
    /// a read-only existence check with no ancestor containment claim.
    fn probe(&self, root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        classify_metadata(fs::symlink_metadata(root.as_path()))
    }
}

fn classify_metadata(result: io::Result<fs::Metadata>) -> Result<RootPresence, RootProbeError> {
    match result {
        Ok(_) => Ok(RootPresence::PresentUnverified),
        // Only the exact path's NotFound means absent. ENOTDIR, EACCES and
        // every other error stay failures rather than being folded into it.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(RootPresence::Absent),
        Err(error) => Err(RootProbeError::new(format!("{:?}: {error}", error.kind()))),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs::{self, File};
    use std::io::Write;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use rustix::fs::{CWD, FileType, Mode, mkfifoat, mknodat};

    use super::*;

    static NEXT_SCRATCH: AtomicU64 = AtomicU64::new(0);

    struct Scratch {
        root: PathBuf,
    }

    impl Scratch {
        fn new(label: &str) -> Self {
            let base = scratch_base();
            fs::create_dir_all(&base).expect("create scratch base");
            let base = fs::canonicalize(&base).expect("canonicalize scratch base");
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time")
                .as_nanos();
            for _ in 0..100 {
                let root = base.join(format!(
                    "nko129-platform-{label}-{}-{nanos}-{}",
                    std::process::id(),
                    NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed)
                ));
                match fs::create_dir(&root) {
                    Ok(()) => return Self { root },
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("create scratch directory {root:?}: {error}"),
                }
            }
            panic!("could not create exclusive scratch directory");
        }

        fn path(&self, name: &str) -> PathBuf {
            self.root.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn scratch_base() -> PathBuf {
        if let Some(path) = std::env::var_os("CARGO_TARGET_TMPDIR") {
            return PathBuf::from(path).join("nko129-platform-unit");
        }
        if let Some(path) = std::env::var_os("CARGO_TARGET_DIR") {
            return PathBuf::from(path).join("nko129-platform-unit");
        }
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src-tauri/target/nko129-platform-unit")
    }

    fn candidate(path: &Path) -> CandidateRoot {
        CandidateRoot::new(path.as_os_str().to_os_string()).expect("valid scratch candidate")
    }

    fn probe_path(path: &Path) -> Result<RootPresence, RootProbeError> {
        LinuxRootProbe.probe(&candidate(path))
    }

    #[test]
    fn missing_exact_path_is_absent() {
        let scratch = Scratch::new("missing");
        assert_eq!(
            probe_path(&scratch.path("does-not-exist")),
            Ok(RootPresence::Absent)
        );
    }

    #[test]
    fn directory_and_regular_file_are_present_unverified() {
        let scratch = Scratch::new("plain");
        let dir = scratch.path("dir");
        fs::create_dir(&dir).expect("create dir");
        let file = scratch.path("file");
        File::create(&file).expect("create file");
        assert_eq!(probe_path(&dir), Ok(RootPresence::PresentUnverified));
        assert_eq!(probe_path(&file), Ok(RootPresence::PresentUnverified));
    }

    #[test]
    fn direct_and_dangling_symlinks_are_present_unverified_without_following() {
        let scratch = Scratch::new("symlink");
        let target = scratch.path("target-file");
        File::create(&target).expect("create target");
        let direct = scratch.path("direct-link");
        symlink(&target, &direct).expect("create direct symlink");
        let dangling = scratch.path("dangling-link");
        symlink(scratch.path("missing-target"), &dangling).expect("create dangling symlink");
        let dir_link = scratch.path("dir-link");
        let real_dir = scratch.path("real-dir");
        fs::create_dir(&real_dir).expect("create real dir");
        symlink(&real_dir, &dir_link).expect("create dir symlink");

        assert_eq!(probe_path(&direct), Ok(RootPresence::PresentUnverified));
        assert_eq!(probe_path(&dangling), Ok(RootPresence::PresentUnverified));
        assert_eq!(probe_path(&dir_link), Ok(RootPresence::PresentUnverified));
    }

    #[test]
    fn fifo_socket_and_device_nodes_are_present_unverified() {
        let scratch = Scratch::new("special");
        let fifo = scratch.path("fifo");
        mkfifoat(CWD, &fifo, Mode::RUSR | Mode::WUSR).expect("create fifo");
        assert_eq!(probe_path(&fifo), Ok(RootPresence::PresentUnverified));

        let socket = scratch.path("socket");
        mknodat(CWD, &socket, FileType::Socket, Mode::RUSR | Mode::WUSR, 0)
            .expect("create socket node");
        assert_eq!(probe_path(&socket), Ok(RootPresence::PresentUnverified));

        let device = Path::new("/dev/null");
        assert_eq!(probe_path(device), Ok(RootPresence::PresentUnverified));
    }

    #[test]
    fn not_a_directory_and_permission_denied_are_failed_not_absent() {
        let scratch = Scratch::new("errors");
        let file = scratch.path("plain-file");
        File::create(&file).expect("create plain file");
        let under_file = file.join("child");
        match probe_path(&under_file) {
            Err(error) => assert!(!error.message().is_empty()),
            other => panic!("NotADirectory must be failed, got {other:?}"),
        }

        let locked = scratch.path("locked");
        fs::create_dir(&locked).expect("create locked dir");
        let under_locked = locked.join("child");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("lock permissions");
        let running_as_root = fs::metadata("/proc/self")
            .map(|metadata| metadata.uid() == 0)
            .unwrap_or(false);
        let observed = probe_path(&under_locked);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700))
            .expect("restore permissions");
        if !running_as_root {
            match observed {
                Err(error) => assert!(!error.message().is_empty()),
                other => panic!("PermissionDenied must be failed, got {other:?}"),
            }
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum SnapshotEntry {
        Directory { mode: u32 },
        File { mode: u32, bytes: Vec<u8> },
        Symlink { target: Vec<u8> },
        Fifo,
    }

    fn snapshot(root: &Path) -> BTreeMap<Vec<u8>, SnapshotEntry> {
        use std::os::unix::ffi::OsStrExt;

        fn visit(path: &Path, out: &mut BTreeMap<Vec<u8>, SnapshotEntry>) {
            let metadata = fs::symlink_metadata(path).expect("snapshot metadata");
            let file_type = metadata.file_type();
            let key = path.as_os_str().as_bytes().to_vec();
            if file_type.is_symlink() {
                let target = fs::read_link(path)
                    .expect("read symlink")
                    .into_os_string()
                    .as_bytes()
                    .to_vec();
                out.insert(key, SnapshotEntry::Symlink { target });
            } else if file_type.is_dir() {
                out.insert(
                    key,
                    SnapshotEntry::Directory {
                        mode: metadata.mode() & 0o777,
                    },
                );
                let mut children: Vec<PathBuf> = fs::read_dir(path)
                    .expect("read dir")
                    .map(|entry| entry.expect("dir entry").path())
                    .collect();
                children.sort();
                for child in children {
                    visit(&child, out);
                }
            } else if file_type.is_file() {
                out.insert(
                    key,
                    SnapshotEntry::File {
                        mode: metadata.mode() & 0o777,
                        bytes: fs::read(path).expect("read file"),
                    },
                );
            } else {
                out.insert(key, SnapshotEntry::Fifo);
            }
        }

        let mut out = BTreeMap::new();
        visit(root, &mut out);
        out
    }

    #[test]
    fn probing_does_not_create_or_change_any_entry_or_file_bytes() {
        let scratch = Scratch::new("snapshot");
        let tree = scratch.path("tree");
        fs::create_dir(&tree).expect("create tree root");
        fs::create_dir(tree.join("sub")).expect("create subdir");
        let file = tree.join("sub/data.bin");
        let mut handle = File::create(&file).expect("create data file");
        handle.write_all(b"before\0bytes\xff").expect("write bytes");
        drop(handle);
        symlink("missing-target", tree.join("dangling")).expect("create symlink");
        mkfifoat(CWD, tree.join("fifo"), Mode::RUSR | Mode::WUSR).expect("create fifo");

        let before = snapshot(&scratch.root);
        let _ = LinuxRootProbe.probe(&candidate(&tree));
        let _ = LinuxRootProbe.probe(&candidate(&file));
        let _ = LinuxRootProbe.probe(&candidate(&tree.join("dangling")));
        let _ = LinuxRootProbe.probe(&candidate(&tree.join("missing")));
        let _ = LinuxRootProbe.probe(&candidate(&scratch.path("absent")));
        let after = snapshot(&scratch.root);

        assert_eq!(
            before, after,
            "read-only probe must not create or modify entries"
        );
    }
}
