use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use crate::{
    CancelFlag, LinuxSelectedFilePort, MAX_SELECTED_FILE_BYTES, MAX_SELECTED_FILE_NAME_BYTES,
    SelectedFilePort, SelectedFileTarget, SelectedFileTargetError, SelectedFileWriteOutcome,
    SelectedFileWriteRequest, SelectedFileWriteRequestError,
};
use nekooffice_storage::selected_file::{
    SelectedFileWriteOutcome as Outcome, SelectedFileWriteRequest as Request,
};
use rustix::io::Errno;

use super::*;
use crate::linux_selected_file::commit::write_with_open;
use crate::linux_selected_file::mapping::{attempt_id_for, map_outcome, map_refusal};
use crate::linux_selected_file::open::{classify_parent_open_error, open_parent_with};
use nekooffice_storage::RefusalReason;

#[test]
fn port_is_stateless_default_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<LinuxSelectedFilePort>();
    let fixture = Fixture::new("stateless");
    let base = fixture.dir("base");
    let path = base.join("a.md");
    let cancel = CancelFlag::new();
    let from_new = LinuxSelectedFilePort::new();
    let _from_default: LinuxSelectedFilePort = Default::default();
    let request = request_for(&path, b"x".to_vec(), 1);
    assert_eq!(from_new.write_new_file(&request, &cancel), Outcome::Created);
}

#[test]
fn platform_reexports_the_frozen_selected_file_surface() {
    assert_eq!(MAX_SELECTED_FILE_BYTES, 8_388_608);
    assert_eq!(MAX_SELECTED_FILE_NAME_BYTES, 255);
    let target = SelectedFileTarget::new("/tmp/reexport-probe.md").expect("valid target");
    let request: SelectedFileWriteRequest =
        SelectedFileWriteRequest::new(target, b"bytes".to_vec(), 1).expect("valid request");
    let _: &Request = &request;
    let _ = SelectedFileTargetError::Empty;
    let _ = SelectedFileWriteRequestError::ZeroAttempt;
    let _: Outcome = SelectedFileWriteOutcome::Created;
    let port: Box<dyn SelectedFilePort> = Box::new(LinuxSelectedFilePort::new());
    let _ = port;
    let _ = CancelFlag::new();
}

#[test]
fn frozen_parent_errno_mapping_matches_card() {
    let cases = [
        (Errno::NOENT, Outcome::ParentMissing),
        (Errno::NOTDIR, Outcome::ParentNotDirectory),
        (Errno::LOOP, Outcome::UnsafePath),
        (Errno::ACCESS, Outcome::PermissionDenied),
        (Errno::PERM, Outcome::PermissionDenied),
        (Errno::NOSYS, Outcome::Unsupported),
        (Errno::INVAL, Outcome::Unsupported),
        (Errno::OPNOTSUPP, Outcome::Unsupported),
        (Errno::MFILE, Outcome::Unavailable),
        (Errno::NOMEM, Outcome::Unavailable),
        (Errno::IO, Outcome::Unavailable),
        (Errno::FAULT, Outcome::Unavailable),
        (Errno::XDEV, Outcome::Unavailable),
        (Errno::AGAIN, Outcome::Unavailable),
    ];
    for (errno, expected) in cases {
        assert_eq!(classify_parent_open_error(errno), expected, "{errno:?}");
    }
}

#[test]
fn open_seam_never_falls_back_and_never_creates() {
    let fixture = Fixture::new("open-seam");
    let base = fixture.dir("base");
    let path = base.join("new.md");
    let request = request_for(&path, b"payload".to_vec(), 3);
    let cancel = CancelFlag::new();
    let before = snapshot_tree(fixture.root());
    let parent = request.target().parent_raw().to_os_string();
    let mut calls = 0;
    let outcome = write_with_open(&request, &cancel, |seen| {
        calls += 1;
        assert_eq!(seen, parent);
        Err(Errno::NOSYS)
    });
    assert_eq!(outcome, Outcome::Unsupported);
    assert_eq!(calls, 1, "openat2 seam must run exactly once");
    assert_eq!(snapshot_tree(fixture.root()), before);
    assert!(!path.exists());

    for (errno, expected) in [
        (Errno::NOENT, Outcome::ParentMissing),
        (Errno::NOTDIR, Outcome::ParentNotDirectory),
        (Errno::LOOP, Outcome::UnsafePath),
        (Errno::ACCESS, Outcome::PermissionDenied),
        (Errno::PERM, Outcome::PermissionDenied),
        (Errno::INVAL, Outcome::Unsupported),
        (Errno::OPNOTSUPP, Outcome::Unsupported),
        (Errno::IO, Outcome::Unavailable),
        (Errno::MFILE, Outcome::Unavailable),
    ] {
        let outcome = open_parent_with(request.target().parent_raw(), |_| Err(errno));
        assert_eq!(outcome.err(), Some(expected), "{errno:?}");
        let outcome = write_with_open(&request, &cancel, |_| Err(errno));
        assert_eq!(outcome, expected, "write {errno:?}");
    }
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn refusal_mapping_covers_every_finite_reason() {
    let cases = [
        (RefusalReason::AlreadyExists, Outcome::TargetExists),
        (RefusalReason::TargetChanged, Outcome::TargetConflict),
        (RefusalReason::TargetUnreadable, Outcome::TargetConflict),
        (RefusalReason::UnsafeReplace, Outcome::TargetConflict),
        (RefusalReason::Cancelled, Outcome::Cancelled),
        (RefusalReason::CandidateRejected, Outcome::Failed),
        (RefusalReason::PersistenceFailed, Outcome::Failed),
        (RefusalReason::LeaseLost, Outcome::Failed),
    ];
    for (reason, expected) in cases {
        assert_eq!(map_refusal(reason), expected, "{reason:?}");
    }
    assert_eq!(map_outcome(None), Outcome::Unconfirmed);
}

#[test]
fn attempt_id_is_deterministic_unique_and_not_clock_or_random_based() {
    assert_eq!(attempt_id_for(1).0, "linux-selected-file-copy:1");
    assert_eq!(attempt_id_for(42), attempt_id_for(42));
    assert_ne!(attempt_id_for(1), attempt_id_for(2));
    assert_ne!(attempt_id_for(u64::MAX), attempt_id_for(u64::MAX - 1));
}

#[test]
fn validation_errors_never_echo_raw_paths_or_touch_disk() {
    let fixture = Fixture::new("validation");
    let base = fixture.dir("base");
    let before = snapshot_tree(fixture.root());
    let long_leaf = format!("{}.md", "a".repeat(MAX_SELECTED_FILE_NAME_BYTES));
    let raw_cases: Vec<(OsString, SelectedFileTargetError)> = vec![
        (OsString::from(""), SelectedFileTargetError::Empty),
        (
            OsString::from("relative.md"),
            SelectedFileTargetError::Relative,
        ),
        (OsString::from("/"), SelectedFileTargetError::RootPath),
        (
            OsString::from("/tmp/x.md/"),
            SelectedFileTargetError::TrailingSeparator,
        ),
        (
            OsString::from("/tmp//x.md"),
            SelectedFileTargetError::EmptySegment,
        ),
        (
            OsString::from("/tmp/./x.md"),
            SelectedFileTargetError::CurrentDirectory,
        ),
        (
            OsString::from("/tmp/../x.md"),
            SelectedFileTargetError::ParentDirectory,
        ),
        (
            OsString::from_vec(b"/tmp/nul\0x.md".to_vec()),
            SelectedFileTargetError::NulByte,
        ),
        (
            OsString::from_vec(b"/tmp/\xff.md".to_vec()),
            SelectedFileTargetError::InvalidLeafEncoding,
        ),
        (
            OsString::from("/tmp/note.txt"),
            SelectedFileTargetError::UnsupportedExtension,
        ),
        (
            OsString::from(format!("/tmp/{long_leaf}")),
            SelectedFileTargetError::LeafTooLong,
        ),
    ];
    for (raw, expected) in raw_cases {
        let shown = String::from_utf8_lossy(raw.as_os_str().as_bytes()).into_owned();
        let error = SelectedFileTarget::new(raw).expect_err("invalid target must be rejected");
        assert_eq!(error, expected);
        let rendered = format!("{error} {error:?}");
        if !shown.is_empty() {
            assert!(!rendered.contains(&shown), "{rendered}");
        }
        assert!(!rendered.to_lowercase().contains("os error"), "{rendered}");
    }

    let valid = target_for(&base.join("valid.md"));
    assert_eq!(
        SelectedFileWriteRequest::new(valid.clone(), b"x".to_vec(), 0).unwrap_err(),
        SelectedFileWriteRequestError::ZeroAttempt
    );
    assert_eq!(
        SelectedFileWriteRequest::new(valid, vec![0u8; MAX_SELECTED_FILE_BYTES + 1], 1)
            .unwrap_err(),
        SelectedFileWriteRequestError::BytesTooLong
    );
    assert_eq!(snapshot_tree(fixture.root()), before);
}

#[test]
fn outcome_and_request_debug_do_not_leak_raw_paths_or_os_strings() {
    let fixture = Fixture::new("no-leak");
    let secret = "selected-secret-raw-\u{00e9}";
    let missing = fixture.path(secret).join("copy.md");
    let outcome = write(&missing, b"x".to_vec(), 1);
    assert_eq!(outcome, Outcome::ParentMissing);
    let rendered = format!("{outcome} {outcome:?}");
    assert_eq!(rendered, "ParentMissing ParentMissing");
    assert!(!rendered.contains(secret));
    assert!(!rendered.to_lowercase().contains("os error"));
    assert!(!rendered.contains("No such file"));

    let target = target_for(&fixture.path("leak-check.md"));
    let debug = format!("{target:?}");
    assert!(!debug.contains("leak-check"));
    assert!(debug.contains("raw_len="));
    let request = SelectedFileWriteRequest::new(target, b"hidden-bytes\0\xff".to_vec(), 9)
        .expect("valid request");
    let debug = format!("{request:?}");
    assert!(!debug.contains("hidden-bytes"));
    assert!(!debug.contains("leak-check"));
    assert!(debug.contains("attempt=9"));
}
