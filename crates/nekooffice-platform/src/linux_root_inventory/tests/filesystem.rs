use std::collections::HashSet;
use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use nekooffice_storage::root_inventory::{
    RootInventoryEntryKind, RootInventoryFailure, RootInventoryListing, RootInventorySizeTotal,
    RootInventoryTruncation,
};
use rustix::fs::{CWD, FileType, Mode, makedev, mkfifoat, mknodat};
use rustix::process::geteuid;

use crate::linux_root_inventory::directory::list_from_open;
use crate::linux_root_inventory::open::open_root;

use super::*;

fn list_with_timeout(
    path: &Path,
    timeout: Duration,
) -> Result<Result<RootInventoryListing, RootInventoryFailure>, ()> {
    let request = request_for(path);
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let result = port().list_top_level(&request);
        let _ = sender.send(result);
    });
    let received = receiver.recv_timeout(timeout).map_err(|_| ());
    if received.is_err() {
        // The worker may still be blocked on a FIFO open; the test fails fast
        // instead of hanging the harness.
        return Err(());
    }
    handle.join().expect("listing thread must not panic");
    Ok(received.expect("checked channel"))
}

/// `sun_path` is capped at 108 bytes and the project target path is longer,
/// so bind through `/proc/self/fd/<dirfd>` (a short path that resolves to the
/// fixture directory) instead of the long absolute path.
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
            eprintln!("blocked: unix socket bind failed: {error}");
            None
        }
    }
}

#[test]
fn missing_file_final_symlink_and_ancestor_symlink_roots_are_classified() {
    let fixture = Fixture::new("root-classes");

    let missing = fixture.path("missing").join("nested");
    assert_eq!(
        expect_failure(list(&missing)),
        RootInventoryFailure::RootMissing
    );

    let file_root = fixture.path("file-root");
    fs::write(&file_root, b"not a directory").expect("write file root");
    assert_eq!(
        expect_failure(list(&file_root)),
        RootInventoryFailure::RootNotDirectory
    );

    let real = fixture.dir("real");
    fs::create_dir(real.join("sub")).expect("create sub");
    let final_link = fixture.path("final-link");
    symlink(&real, &final_link).expect("final symlink");
    assert_eq!(
        expect_failure(list(&final_link)),
        RootInventoryFailure::UnsafePath
    );

    let dangling = fixture.path("dangling-link");
    symlink("no-such-target", &dangling).expect("dangling symlink");
    assert_eq!(
        expect_failure(list(&dangling)),
        RootInventoryFailure::UnsafePath
    );

    let ancestor_link = fixture.path("ancestor-link");
    symlink(&real, &ancestor_link).expect("ancestor symlink");
    let through_ancestor = ancestor_link.join("sub");
    assert_eq!(
        expect_failure(list(&through_ancestor)),
        RootInventoryFailure::UnsafePath
    );
}

#[test]
fn empty_directory_lists_no_entries_with_known_zero() {
    let fixture = Fixture::new("empty");
    let listing = expect_listing(list(fixture.root()));
    assert!(listing.entries().is_empty());
    assert_eq!(listing.truncated(), None);
    assert_eq!(listing.size_total(), RootInventorySizeTotal::Known(0));
}

#[test]
fn hidden_dotfile_is_listed_while_exact_dot_entries_are_skipped() {
    let fixture = Fixture::new("hidden");
    fs::write(fixture.path(".hidden"), b"seven!!").expect("write hidden");
    fs::write(fixture.path("..not-parent"), b"x").expect("write double dot prefix");
    let listing = expect_listing(list(fixture.root()));
    let entries = entry_names_kind(&listing);
    assert_eq!(entries.len(), 2);
    assert!(entries.contains(&(b".hidden".to_vec(), RootInventoryEntryKind::RegularFile)));
    assert!(entries.contains(&(
        b"..not-parent".to_vec(),
        RootInventoryEntryKind::RegularFile
    )));
    let size_of = |name: &[u8]| {
        listing
            .entries()
            .iter()
            .find(|entry| entry.name().as_os_str().as_bytes() == name)
            .and_then(|entry| entry.size_bytes())
    };
    assert_eq!(size_of(b".hidden"), Some(7));
    assert_eq!(size_of(b"..not-parent"), Some(1));
    assert_eq!(listing.truncated(), None);
}

#[test]
fn non_utf8_names_keep_their_raw_bytes() {
    let fixture = Fixture::new("non-utf8");
    let raw = raw_name(b"bad\xff\xfe-name");
    fs::write(fixture.root().join(&raw), b"abc").expect("write non-utf8 name");
    let listing = expect_listing(list(fixture.root()));
    assert_eq!(names_of(&listing), vec![raw.as_bytes().to_vec()]);
    assert_eq!(
        listing.entries()[0].kind(),
        RootInventoryEntryKind::RegularFile
    );
    assert_eq!(listing.entries()[0].size_bytes(), Some(3));
}

#[test]
fn lists_all_kinds_without_recursing_or_opening_fifo() {
    let fixture = Fixture::new("kinds");
    let root = fixture.root();
    fs::write(root.join("file"), b"12345").expect("write file");
    symlink("missing-target", root.join("link")).expect("dangling symlink");

    let sub = fixture.dir("sub");
    fs::write(sub.join("inner"), b"inner").expect("write inner");
    mkfifoat(CWD, sub.join("inner-pipe"), Mode::RUSR | Mode::WUSR)
        .expect("create FIFO inside subdirectory");

    mkfifoat(CWD, fixture.path("pipe"), Mode::RUSR | Mode::WUSR).expect("create FIFO");
    let listener = bind_unix_socket(root, "sock");
    let device_path = fixture.path("device");
    let device_created = match mknodat(
        CWD,
        &device_path,
        FileType::CharacterDevice,
        Mode::RUSR | Mode::WUSR,
        makedev(1, 3),
    ) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("blocked: device node creation is not permitted here: {error:?}");
            false
        }
    };

    let listing = match list_with_timeout(root, Duration::from_secs(10)) {
        Ok(Ok(listing)) => listing,
        Ok(Err(error)) => panic!("expected listing, got {error:?}"),
        Err(()) => panic!("listing blocked, likely because a FIFO was opened"),
    };
    let entries = entry_names_kind(&listing);
    let find = |name: &[u8]| {
        entries
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, kind)| *kind)
    };
    assert_eq!(find(b"file"), Some(RootInventoryEntryKind::RegularFile));
    assert_eq!(find(b"sub"), Some(RootInventoryEntryKind::Directory));
    assert_eq!(find(b"link"), Some(RootInventoryEntryKind::Symlink));
    assert_eq!(find(b"pipe"), Some(RootInventoryEntryKind::Fifo));
    if listener.is_some() {
        assert_eq!(find(b"sock"), Some(RootInventoryEntryKind::Socket));
    }
    if device_created {
        assert_eq!(
            find(b"device"),
            Some(RootInventoryEntryKind::CharacterDevice)
        );
    }
    assert!(
        !entries
            .iter()
            .any(|(name, _)| name == b"inner" || name == b"inner-pipe"),
        "subdirectory contents must not be recursed into"
    );
    for entry in listing.entries() {
        match entry.kind() {
            RootInventoryEntryKind::RegularFile => assert!(entry.size_bytes().is_some()),
            _ => assert_eq!(entry.size_bytes(), None, "{:?}", entry.kind()),
        }
    }
    assert_eq!(listing.size_total(), RootInventorySizeTotal::Known(5));
    drop(listener);
}

#[test]
fn regular_file_sizes_and_total_are_metadata_only_and_tree_is_unchanged() {
    let fixture = Fixture::new("sizes-readonly");
    let root = fixture.root();
    let sentinels: [(&str, &[u8]); 4] = [
        ("zero", b""),
        ("one", b"1"),
        ("mid", &[0x2A; 100]),
        ("big", &[0x55; 4096]),
    ];
    for (name, bytes) in sentinels {
        fs::write(root.join(name), bytes).expect("write sentinel");
    }
    fs::create_dir(root.join("sub")).expect("create subdir");
    fs::write(root.join("sub").join("inner"), b"inner-bytes").expect("write inner");
    symlink("one", root.join("link")).expect("symlink");

    let before = snapshot_tree(root);
    let listing = expect_listing(list(root));
    let after = snapshot_tree(root);
    assert_eq!(
        after, before,
        "listing must not change tree metadata or bytes"
    );

    let entries = entry_names_kind(&listing);
    assert!(!entries.iter().any(|(name, _)| name == b"inner"));
    let size_of = |name: &[u8]| {
        listing
            .entries()
            .iter()
            .find(|entry| entry.name().as_os_str().as_bytes() == name)
            .and_then(|entry| entry.size_bytes())
    };
    assert_eq!(size_of(b"zero"), Some(0));
    assert_eq!(size_of(b"one"), Some(1));
    assert_eq!(size_of(b"mid"), Some(100));
    assert_eq!(size_of(b"big"), Some(4096));
    assert_eq!(size_of(b"sub"), None);
    assert_eq!(size_of(b"link"), None);
    assert_eq!(listing.size_total(), RootInventorySizeTotal::Known(4197));
    assert_eq!(listing.truncated(), None);

    for (name, bytes) in sentinels {
        assert_eq!(
            fs::read(root.join(name)).expect("read sentinel"),
            bytes,
            "sentinel bytes for {name} must be unchanged"
        );
    }
}

#[test]
fn real_entry_limit_boundary_is_32_exact_and_33_truncated() {
    let fixture = Fixture::new("entry-limit");
    let mut created = HashSet::new();
    for index in 0..32 {
        let name = format!("f{index:02}");
        fs::write(fixture.path(&name), b"").expect("write file");
        created.insert(name.into_bytes());
    }
    let listing = expect_listing(list(fixture.root()));
    assert_eq!(listing.entries().len(), 32);
    assert_eq!(listing.truncated(), None);
    let listed: HashSet<Vec<u8>> = names_of(&listing).into_iter().collect();
    assert_eq!(listed, created);

    fs::write(fixture.path("f32"), b"").expect("write 33rd file");
    created.insert(b"f32".to_vec());
    let listing = expect_listing(list(fixture.root()));
    assert_eq!(listing.entries().len(), 32);
    assert_eq!(
        listing.truncated(),
        Some(RootInventoryTruncation::EntryLimit)
    );
    let listed: HashSet<Vec<u8>> = names_of(&listing).into_iter().collect();
    assert_eq!(listed.len(), 32);
    assert!(listed.is_subset(&created), "every listed name must exist");
}

#[test]
fn real_255_byte_name_is_listed_and_256_is_blocked() {
    let fixture = Fixture::new("name-length");
    let name_255 = long_name(255, b'N');
    fs::write(fixture.root().join(&name_255), b"ok").expect("write 255-byte name");
    let listing = expect_listing(list(fixture.root()));
    assert_eq!(listing.entries().len(), 1);
    assert_eq!(listing.entries()[0].name().byte_len(), 255);
    assert_eq!(listing.entries()[0].size_bytes(), Some(2));
    assert_eq!(listing.truncated(), None);

    let name_256 = long_name(256, b'M');
    match fs::write(fixture.root().join(&name_256), b"no") {
        Ok(()) => panic!("filesystem unexpectedly accepted a 256-byte entry name"),
        Err(error) => {
            eprintln!("blocked: 256-byte name creation failed on this filesystem: {error:?}");
        }
    }
    let listing = expect_listing(list(fixture.root()));
    assert_eq!(listing.entries().len(), 1);
    assert_eq!(listing.truncated(), None);
}

#[test]
fn real_total_name_bytes_boundaries_4096_and_4097() {
    let fixture = Fixture::new("name-total");
    for index in 0..16 {
        let name = long_name(255, b'A' + index);
        fs::write(fixture.root().join(&name), b"").expect("write long name");
    }
    fs::write(fixture.root().join(long_name(16, b'Z')), b"").expect("write 16-byte name");
    let listing = expect_listing(list(fixture.root()));
    assert_eq!(listing.entries().len(), 17);
    assert_eq!(name_bytes_sum(&listing), 4096);
    assert_eq!(listing.truncated(), None);

    fs::write(fixture.path("x"), b"").expect("write extra byte name");
    let listing = expect_listing(list(fixture.root()));
    assert_eq!(
        listing.truncated(),
        Some(RootInventoryTruncation::TotalNameBytes)
    );
    assert_eq!(listing.entries().len(), 17);
    let listed_sum = name_bytes_sum(&listing);
    assert!(
        (3842..=4096).contains(&listed_sum),
        "truncated prefix name bytes out of range: {listed_sum}"
    );
}

#[test]
fn listing_uses_the_opened_fd_when_parent_path_is_replaced() {
    let fixture = Fixture::new("parent-replace");
    let target = fixture.dir("target");
    fs::write(target.join("old.txt"), b"old").expect("write old");
    let moved = fixture.path("moved");
    let listing = list_from_open(target.as_os_str(), |base| {
        let fd = open_root(base)?;
        fs::rename(&target, &moved).expect("move opened root");
        let replacement = fixture.path("target");
        fs::create_dir(&replacement).expect("create replacement dir");
        fs::write(replacement.join("new.txt"), b"new").expect("write new");
        Ok(fd)
    })
    .expect("listing from opened fd");
    assert_eq!(names_of(&listing), vec![b"old.txt".to_vec()]);

    let target_two = fixture.dir("target-two");
    fs::write(target_two.join("original.txt"), b"orig").expect("write original");
    let moved_two = fixture.path("moved-two");
    let evil = fixture.dir("evil");
    fs::write(evil.join("evil.txt"), b"evil").expect("write evil");
    let listing = list_from_open(target_two.as_os_str(), |base| {
        let fd = open_root(base)?;
        fs::rename(&target_two, &moved_two).expect("move opened root");
        symlink(&evil, &target_two).expect("replace root path with symlink");
        Ok(fd)
    })
    .expect("listing from opened fd after symlink swap");
    assert_eq!(names_of(&listing), vec![b"original.txt".to_vec()]);
}

#[test]
fn concurrent_child_rename_yields_only_a_listing_or_unavailable() {
    let fixture = Fixture::new("concurrent-rename");
    fs::write(fixture.path("a"), b"a").expect("write file");
    let root = fixture.root().to_path_buf();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_worker = Arc::clone(&stop);
    let worker_root = root.clone();
    let handle = thread::spawn(move || {
        while !stop_worker.load(Ordering::Relaxed) {
            let _ = fs::rename(worker_root.join("a"), worker_root.join("b"));
            let _ = fs::rename(worker_root.join("b"), worker_root.join("a"));
        }
    });
    for _ in 0..100 {
        match list(&root) {
            Ok(listing) => {
                assert!(listing.entries().len() <= 1);
                assert_eq!(listing.truncated(), None);
            }
            Err(RootInventoryFailure::Unavailable) => {}
            Err(other) => panic!("unexpected failure during concurrent rename: {other:?}"),
        }
    }
    stop.store(true, Ordering::Relaxed);
    handle.join().expect("rename thread");
}

#[test]
fn root_permission_denied_is_mapped_or_blocked_for_root() {
    let fixture = Fixture::new("permission");
    let dir = fixture.dir("locked");
    fs::write(dir.join("child"), b"x").expect("write child");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o000)).expect("chmod 000");
    let result = list(&dir);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("restore chmod");
    if geteuid().is_root() {
        eprintln!("blocked: euid 0 bypasses directory permission checks");
        match result {
            Ok(_) | Err(RootInventoryFailure::PermissionDenied) => {}
            Err(other) => panic!("unexpected root result: {other:?}"),
        }
        return;
    }
    assert_eq!(
        expect_failure(result),
        RootInventoryFailure::PermissionDenied
    );
}

#[test]
fn statat_failure_fails_closed_instead_of_returning_empty_or_partial() {
    let fixture = Fixture::new("statat-failure");
    let dir = fixture.dir("no-exec");
    fs::write(dir.join("child"), b"x").expect("write child");
    // Read without search lets openat2/readdir see the name but leaves child
    // statat without execute permission.
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o400)).expect("chmod 400");
    let result = list(&dir);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("restore chmod");
    if geteuid().is_root() {
        eprintln!("blocked: euid 0 bypasses directory permission checks");
        return;
    }
    match result {
        Err(RootInventoryFailure::Unavailable) => {}
        Err(RootInventoryFailure::PermissionDenied) => {
            eprintln!("blocked: openat2 required search permission on the 0400 directory");
        }
        Ok(listing) => {
            panic!("statat failure must not produce a partial or empty listing: {listing:?}")
        }
        Err(other) => panic!("unexpected failure: {other:?}"),
    }
}
