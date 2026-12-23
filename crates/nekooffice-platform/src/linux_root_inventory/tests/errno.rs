use std::fs;
use std::os::fd::OwnedFd;

use nekooffice_storage::root_inventory::RootInventoryFailure;
use rustix::io::Errno;

use crate::linux_root_inventory::directory::list_from_open;
use crate::linux_root_inventory::open::{classify_open_error, open_root_with};

use super::*;

#[test]
fn frozen_errno_classification_matches_g7() {
    let cases = [
        (Errno::NOENT, RootInventoryFailure::RootMissing),
        (Errno::NOTDIR, RootInventoryFailure::RootNotDirectory),
        (Errno::LOOP, RootInventoryFailure::UnsafePath),
        (Errno::ACCESS, RootInventoryFailure::PermissionDenied),
        (Errno::PERM, RootInventoryFailure::PermissionDenied),
        (Errno::NOSYS, RootInventoryFailure::Unsupported),
        (Errno::INVAL, RootInventoryFailure::Unsupported),
        (Errno::OPNOTSUPP, RootInventoryFailure::Unsupported),
        (Errno::MFILE, RootInventoryFailure::Unavailable),
        (Errno::NOMEM, RootInventoryFailure::Unavailable),
        (Errno::IO, RootInventoryFailure::Unavailable),
        (Errno::FAULT, RootInventoryFailure::Unavailable),
        (Errno::XDEV, RootInventoryFailure::Unavailable),
        (Errno::AGAIN, RootInventoryFailure::Unavailable),
    ];
    for (errno, expected) in cases {
        assert_eq!(classify_open_error(errno), expected, "{errno:?}");
    }
}

#[test]
fn open_root_with_maps_errno_and_never_falls_back_on_an_openable_path() {
    let fixture = Fixture::new("open-seam");
    let base = fixture.dir("real");
    let base_os = base.as_os_str();
    // The path is a real openable directory, so a fallback plain open would
    // succeed; the seam must still fail closed on NOSYS.
    let mut calls = 0;
    let result = open_root_with(base_os, |path| {
        calls += 1;
        assert_eq!(path, base_os);
        Err(Errno::NOSYS)
    });
    assert_eq!(
        result.err(),
        Some(RootInventoryFailure::Unsupported),
        "openat2 unsupported must not fall back to a plain open"
    );
    assert_eq!(calls, 1);

    let expected = [
        (Errno::NOENT, RootInventoryFailure::RootMissing),
        (Errno::LOOP, RootInventoryFailure::UnsafePath),
        (Errno::ACCESS, RootInventoryFailure::PermissionDenied),
        (Errno::IO, RootInventoryFailure::Unavailable),
    ];
    for (errno, failure) in expected {
        let result = open_root_with(base_os, |_| Err(errno));
        assert_eq!(result.err(), Some(failure), "{errno:?}");
    }
}

#[test]
fn list_from_open_propagates_open_failure_without_enumerating() {
    let fixture = Fixture::new("list-open-failure");
    let base = fixture.dir("real");
    fs::write(base.join("a.txt"), b"hello").expect("write file");
    let base_os = base.as_os_str();
    let mut calls = 0;
    let result = list_from_open(base_os, |path| {
        calls += 1;
        assert_eq!(path, base_os);
        Err(RootInventoryFailure::Unsupported)
    });
    assert_eq!(result.err(), Some(RootInventoryFailure::Unsupported));
    assert_eq!(calls, 1);
}

#[test]
fn list_from_open_maps_unreadable_directory_fd_to_unavailable() {
    let fixture = Fixture::new("read-from-failure");
    let file_path = fixture.path("regular.bin");
    fs::write(&file_path, b"not a directory").expect("write file");
    let file = fs::File::open(&file_path).expect("open regular file");
    let fd: OwnedFd = file.into();
    let result = list_from_open(file_path.as_os_str(), |_| Ok(fd));
    assert_eq!(
        result.err(),
        Some(RootInventoryFailure::Unavailable),
        "Dir::read_from on a non-directory fd must fail closed"
    );
}
