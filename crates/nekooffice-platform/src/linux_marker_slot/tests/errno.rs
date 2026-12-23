use std::fs;

use nekooffice_storage::migration_marker::{
    MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort,
};
use rustix::io::Errno;

use super::*;
use crate::linux_marker_slot::bind::bind_with;
use crate::linux_marker_slot::inspect::inspect_with;
use crate::linux_marker_slot::open::{classify_open_error, open_with};

#[test]
fn port_is_stateless_default_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<LinuxMarkerSlotPort>();
    let from_new = LinuxMarkerSlotPort::new();
    let from_default: LinuxMarkerSlotPort = Default::default();
    let fixture = Fixture::new("stateless");
    let base = fixture.base("base");
    let request = request_for(&base);
    assert_eq!(
        from_new.inspect(&request).expect("inspect"),
        from_default.inspect(&request).expect("inspect")
    );
}

#[test]
fn frozen_errno_classification_matches_card() {
    let cases = [
        (Errno::NOENT, MarkerSlotFailure::BaseMissing),
        (Errno::NOTDIR, MarkerSlotFailure::BaseNotDirectory),
        (Errno::LOOP, MarkerSlotFailure::UnsafePath),
        (Errno::ACCESS, MarkerSlotFailure::PermissionDenied),
        (Errno::PERM, MarkerSlotFailure::PermissionDenied),
        (Errno::NOSYS, MarkerSlotFailure::Unsupported),
        (Errno::INVAL, MarkerSlotFailure::Unsupported),
        (Errno::OPNOTSUPP, MarkerSlotFailure::Unsupported),
        (Errno::MFILE, MarkerSlotFailure::Unavailable),
        (Errno::NOMEM, MarkerSlotFailure::Unavailable),
        (Errno::IO, MarkerSlotFailure::Unavailable),
        (Errno::FAULT, MarkerSlotFailure::Unavailable),
        (Errno::XDEV, MarkerSlotFailure::Unavailable),
        (Errno::AGAIN, MarkerSlotFailure::Unavailable),
    ];
    for (errno, expected) in cases {
        assert_eq!(classify_open_error(errno), expected, "{errno:?}");
    }
}

#[test]
fn open_seam_never_falls_back_to_a_plain_open() {
    let fixture = Fixture::new("open-seam");
    let base = fixture.base("openable");
    let base_os = base.as_os_str();
    let mut calls = 0;
    let result = open_with(base_os, |path| {
        calls += 1;
        assert_eq!(path, base_os);
        Err(Errno::NOSYS)
    });
    assert_eq!(result.err(), Some(MarkerSlotFailure::Unsupported));
    assert_eq!(calls, 1, "openat2 seam must run exactly once");

    for (errno, expected) in [
        (Errno::NOENT, MarkerSlotFailure::BaseMissing),
        (Errno::NOTDIR, MarkerSlotFailure::BaseNotDirectory),
        (Errno::LOOP, MarkerSlotFailure::UnsafePath),
        (Errno::ACCESS, MarkerSlotFailure::PermissionDenied),
        (Errno::PERM, MarkerSlotFailure::PermissionDenied),
        (Errno::INVAL, MarkerSlotFailure::Unsupported),
        (Errno::OPNOTSUPP, MarkerSlotFailure::Unsupported),
        (Errno::IO, MarkerSlotFailure::Unavailable),
        (Errno::MFILE, MarkerSlotFailure::Unavailable),
    ] {
        let result = open_with(base_os, |_| Err(errno));
        assert_eq!(result.err(), Some(expected), "{errno:?}");
    }
}

#[test]
fn inspect_and_bind_propagate_open_seam_failures_without_touching_the_base() {
    let fixture = Fixture::new("seam-port");
    let base = fixture.base("real");
    let sentinel = base.join("sentinel.bin");
    fs::write(&sentinel, b"untouched\0\xFF").expect("write sentinel");
    let before = snapshot_tree(fixture.root());
    let request = request_for(&base);

    for (errno, expected) in [
        (Errno::NOSYS, MarkerSlotFailure::Unsupported),
        (Errno::INVAL, MarkerSlotFailure::Unsupported),
        (Errno::OPNOTSUPP, MarkerSlotFailure::Unsupported),
        (Errno::MFILE, MarkerSlotFailure::Unavailable),
        (Errno::IO, MarkerSlotFailure::Unavailable),
        (Errno::NOENT, MarkerSlotFailure::BaseMissing),
        (Errno::NOTDIR, MarkerSlotFailure::BaseNotDirectory),
        (Errno::LOOP, MarkerSlotFailure::UnsafePath),
        (Errno::ACCESS, MarkerSlotFailure::PermissionDenied),
    ] {
        let inspected = inspect_with(&request, |_| Err(errno), |_| {});
        assert_eq!(inspected.err(), Some(expected), "inspect {errno:?}");
        let bound = bind_with(&request, |_| Err(errno));
        assert_eq!(bound.err(), Some(expected), "bind {errno:?}");
    }
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn failures_never_leak_raw_paths_or_os_error_strings() {
    let fixture = Fixture::new("no-leak");
    let raw_name = "nko-raw-secret-base-\u{00e9}";
    let missing = fixture.path(raw_name);
    let failure = expect_failure(inspect(&missing));
    assert_eq!(failure, MarkerSlotFailure::BaseMissing);
    let rendered = format!("{failure:?}");
    assert!(!rendered.contains(raw_name), "{rendered}");
    assert!(!rendered.contains("No such file"), "{rendered}");
    assert!(!rendered.to_lowercase().contains("os error"), "{rendered}");

    let base = fixture.base("base");
    fs::write(base.join("nekooffice.migration"), b"x").expect("marker");
    assert_eq!(present_bytes(expect_outcome(inspect(&base))), b"x".to_vec());
    let outcome: MarkerInspectOutcome = expect_outcome(inspect(&base));
    assert!(matches!(outcome, MarkerInspectOutcome::Present(_)));
    let debug = format!("{outcome:?}");
    assert!(!debug.contains("nekooffice.migration"), "{debug}");
    assert!(!debug.contains(raw_name), "{debug}");
    assert!(raw_path_contains(&base, "base"));
}
