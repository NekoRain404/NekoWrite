use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use rustix::fs::{CWD, FileType, Mode, makedev, mkfifoat, mknodat};
use rustix::process::geteuid;

use super::*;

fn write_with_timeout(path: &Path, bytes: Vec<u8>, attempt: u64) -> Outcome {
    let request = request_for(path, bytes, attempt);
    let (sender, receiver) = mpsc::channel();
    let _worker = thread::spawn(move || {
        let outcome = port().write_new_file(&request, &CancelFlag::new());
        let _ = sender.send(outcome);
    });
    receiver
        .recv_timeout(Duration::from_secs(2))
        .expect("existing leaf must not block on open")
}

fn bind_unix_socket(dir: &Path, name: &str) -> Option<UnixListener> {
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

#[test]
fn existing_leaf_types_are_target_exists_without_overwrite_or_blocking() {
    let fixture = Fixture::new("existing-types");
    let base = fixture.dir("base");

    let regular = base.join("regular.md");
    fs::write(&regular, b"existing regular\0\xff").expect("write regular");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&regular, b"replacement".to_vec(), 1),
        Outcome::TargetExists
    );
    assert_eq!(
        fs::read(&regular).expect("regular bytes"),
        b"existing regular\0\xff"
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    fs::remove_file(&regular).expect("remove regular");

    let directory = base.join("directory.md");
    fs::create_dir(&directory).expect("create directory leaf");
    fs::write(directory.join("inside.bin"), b"inside").expect("write inside");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&directory, b"replacement".to_vec(), 2),
        Outcome::TargetExists
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    fs::remove_dir_all(&directory).expect("remove directory leaf");

    let outside = fixture.path("outside-target.bin");
    fs::write(&outside, b"symlink target").expect("write symlink target");
    let link = base.join("link.md");
    symlink(&outside, &link).expect("create symlink leaf");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&link, b"replacement".to_vec(), 3),
        Outcome::TargetExists
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    assert_eq!(
        fs::read(&outside).expect("outside bytes"),
        b"symlink target"
    );
    fs::remove_file(&link).expect("remove symlink");

    let dangling = base.join("dangling.mdx");
    let dangling_target = fixture.path("must-not-be-created.txt");
    symlink(&dangling_target, &dangling).expect("dangling symlink leaf");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&dangling, b"replacement".to_vec(), 4),
        Outcome::TargetExists
    );
    assert!(
        !dangling_target.exists(),
        "dangling symlink must not be followed"
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    fs::remove_file(&dangling).expect("remove dangling symlink");

    let fifo = base.join("pipe.md");
    mkfifoat(CWD, &fifo, Mode::RUSR | Mode::WUSR).expect("create FIFO leaf");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write_with_timeout(&fifo, b"replacement".to_vec(), 5),
        Outcome::TargetExists
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
    fs::remove_file(&fifo).expect("remove FIFO");

    if let Some(_listener) = bind_unix_socket(&base, "socket.md") {
        let socket = base.join("socket.md");
        let before = snapshot_tree(fixture.root());
        assert_eq!(
            write_with_timeout(&socket, b"replacement".to_vec(), 6),
            Outcome::TargetExists
        );
        assert_eq!(snapshot_tree(fixture.root()), before);
        fs::remove_file(&socket).expect("remove socket");
    }

    let device = base.join("device.md");
    match mknodat(
        CWD,
        &device,
        FileType::CharacterDevice,
        Mode::RUSR | Mode::WUSR,
        makedev(1, 3),
    ) {
        Ok(()) => {
            let before = snapshot_tree(fixture.root());
            assert_eq!(
                write(&device, b"replacement".to_vec(), 7),
                Outcome::TargetExists
            );
            assert_eq!(snapshot_tree(fixture.root()), before);
            fs::remove_file(&device).expect("remove device");
        }
        Err(error) => eprintln!("blocked: device leaf creation unavailable here: {error:?}"),
    }
}

#[test]
fn parent_open_failures_never_create_parents_or_files() {
    let fixture = Fixture::new("parent-failures");

    let missing_parent = fixture.path("missing");
    let missing_target = missing_parent.join("copy.md");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&missing_target, b"x".to_vec(), 1),
        Outcome::ParentMissing
    );
    assert!(!missing_parent.exists());
    assert_eq!(snapshot_tree(fixture.root()), before);

    let file_parent = fixture.path("file-parent");
    fs::write(&file_parent, b"not a directory").expect("write file parent");
    let file_target = file_parent.join("copy.md");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&file_target, b"x".to_vec(), 2),
        Outcome::ParentNotDirectory
    );
    assert_eq!(
        fs::read(&file_parent).expect("parent file"),
        b"not a directory"
    );
    assert_eq!(snapshot_tree(fixture.root()), before);

    let real = fixture.dir("real");
    fs::create_dir(real.join("sub")).expect("create sub");
    let final_link = fixture.path("final-link");
    symlink(&real, &final_link).expect("final parent symlink");
    assert_eq!(
        write(&final_link.join("copy.md"), b"x".to_vec(), 3),
        Outcome::UnsafePath
    );
    assert!(!real.join("copy.md").exists());

    let ancestor_link = fixture.path("ancestor-link");
    symlink(&real, &ancestor_link).expect("ancestor symlink");
    assert_eq!(
        write(&ancestor_link.join("sub/copy.md"), b"x".to_vec(), 4),
        Outcome::UnsafePath
    );
    assert!(!real.join("sub").join("copy.md").exists());

    let dangling_link = fixture.path("dangling-parent");
    symlink(fixture.path("no-such-parent"), &dangling_link).expect("dangling parent symlink");
    assert_eq!(
        write(&dangling_link.join("copy.md"), b"x".to_vec(), 5),
        Outcome::UnsafePath
    );
    assert!(!fixture.path("no-such-parent").exists());

    let denied = fixture.dir("denied");
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).expect("chmod 000");
    let denied_target = denied.join("copy.md");
    let outcome = write(&denied_target, b"x".to_vec(), 6);
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).expect("restore chmod");
    if geteuid().as_raw() == 0 {
        if outcome == Outcome::Created {
            let _ = fs::remove_file(&denied_target);
        }
        eprintln!("blocked: euid 0 bypasses parent permission checks");
    } else {
        assert_eq!(outcome, Outcome::PermissionDenied);
        assert!(!denied_target.exists());
    }
}

#[test]
fn failed_writes_leave_existing_tree_snapshot_unchanged() {
    let fixture = Fixture::new("failure-snapshot");
    let base = fixture.dir("base");
    fs::write(base.join("sentinel.bin"), b"sentinel\0\xff").expect("write sentinel");
    fs::write(base.join("existing.md"), b"keep me").expect("write existing");
    let before = snapshot_tree(fixture.root());
    assert_eq!(
        write(&base.join("existing.md"), b"overwrite".to_vec(), 1),
        Outcome::TargetExists
    );
    assert_eq!(
        write(&fixture.path("missing/copy.md"), b"x".to_vec(), 2),
        Outcome::ParentMissing
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
}
