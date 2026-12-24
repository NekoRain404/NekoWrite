//! NKO-101/103 pure read-only selected-file open protocol tests. No filesystem
//! IO is exercised; the platform adapter owns all IO.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nekooffice_storage::selected_file::{
    CancelFlag, CreatedFileBaseline, MAX_SELECTED_FILE_BYTES, SelectedFileTarget,
};
use nekooffice_storage::selected_file_read::{
    SelectedFileObjectId, SelectedFileObjectIdError as ObjectError, SelectedFileReadOutcome as O,
    SelectedFileReadPort, SelectedFileReadRequest, SelectedFileReadRequestError as RequestError,
    SelectedFileReadSnapshot, SelectedFileReadSnapshotError as SnapshotError,
};
use nekooffice_storage::{Fingerprint, TargetIdentity};

fn target() -> SelectedFileTarget {
    SelectedFileTarget::new("/fixture/private-sentinel/note.mdx").expect("valid target")
}

fn identity() -> TargetIdentity {
    TargetIdentity("linux:dev=1:ino=2:private-sentinel".to_owned())
}

fn object() -> SelectedFileObjectId {
    SelectedFileObjectId::new(identity()).expect("non-empty identity")
}

fn baseline() -> CreatedFileBaseline {
    CreatedFileBaseline::new(
        identity(),
        Fingerprint("private-sentinel-content".to_owned()),
    )
    .expect("valid baseline")
}

fn snapshot(bytes: Vec<u8>) -> SelectedFileReadSnapshot {
    SelectedFileReadSnapshot::new(bytes, object(), baseline()).expect("valid snapshot")
}

#[test]
fn object_id_rejects_empty_and_debug_hides_identity() {
    assert_eq!(
        SelectedFileObjectId::new(TargetIdentity(String::new())),
        Err(ObjectError::EmptyIdentity)
    );
    let object = object();
    assert_eq!(object.identity(), &identity());
    let debug = format!("{object:?}");
    assert!(!debug.contains("private-sentinel"));
    assert!(!debug.contains("dev=1"));
    assert!(!debug.contains("ino=2"));
    assert_eq!(object.clone(), object);
    let mut set = HashSet::new();
    assert!(set.insert(object.clone()));
    assert!(
        !set.insert(object.clone()),
        "equal object ids must hash and deduplicate"
    );
    assert_eq!(set.len(), 1);
    let other = SelectedFileObjectId::new(TargetIdentity("linux:dev=1:ino=3".to_owned()))
        .expect("other identity");
    assert!(
        set.insert(other),
        "different identities must remain distinct"
    );
    assert_eq!(set.len(), 2);
}

#[test]
fn read_request_requires_nonzero_attempt_and_hides_path() {
    assert_eq!(
        SelectedFileReadRequest::new(target(), 0),
        Err(RequestError::ZeroAttempt)
    );
    let request = SelectedFileReadRequest::new(target(), 23).expect("valid request");
    assert_eq!(request.target(), &target());
    assert_eq!(request.attempt(), 23);
    let debug = format!("{request:?}");
    assert!(debug.contains("attempt=23"));
    assert!(!debug.contains("private-sentinel"));
    assert!(!debug.contains("note.mdx"));
}

#[test]
fn snapshot_rejects_oversize_and_empty_object_and_hides_bytes() {
    let exact = vec![0x5a; MAX_SELECTED_FILE_BYTES];
    let accepted = SelectedFileReadSnapshot::new(exact, object(), baseline())
        .expect("exact 8 MiB snapshot accepted");
    assert_eq!(accepted.bytes().len(), MAX_SELECTED_FILE_BYTES);
    assert_eq!(accepted.object(), &object());
    assert_eq!(accepted.baseline(), &baseline());

    let over = vec![0x5a; MAX_SELECTED_FILE_BYTES + 1];
    assert_eq!(
        SelectedFileReadSnapshot::new(over, object(), baseline()),
        Err(SnapshotError::BytesTooLong)
    );
    let empty_object = SelectedFileObjectId::new(TargetIdentity(String::new()))
        .expect_err("empty object rejected");
    assert_eq!(empty_object, ObjectError::EmptyIdentity);

    let mismatched = SelectedFileReadSnapshot::new(
        b"body".to_vec(),
        object(),
        CreatedFileBaseline::new(
            TargetIdentity("linux:dev=1:ino=999".to_owned()),
            Fingerprint("private-sentinel-content".to_owned()),
        )
        .expect("other baseline"),
    );
    assert_eq!(mismatched, Err(SnapshotError::ObjectBaselineMismatch));

    let secret = b"private-sentinel-body".to_vec();
    let debug = format!("{:?}", snapshot(secret));
    assert!(debug.contains("bytes_len="));
    assert!(debug.contains("object_len="));
    assert!(debug.contains("baseline_identity_len="));
    assert!(debug.contains("baseline_content_len="));
    assert!(!debug.contains("private-sentinel"));
    assert!(!debug.contains("dev=1"));
    assert!(!debug.contains("ino=2"));
}

#[test]
fn outcomes_are_finite_and_have_no_unconfirmed_or_write_success() {
    let all = [
        O::Read(snapshot(b"body".to_vec())),
        O::Missing,
        O::Unsafe,
        O::UnsafePath,
        O::ParentMissing,
        O::ParentNotDirectory,
        O::TooLarge,
        O::Changed,
        O::PermissionDenied,
        O::Unsupported,
        O::Cancelled,
        O::Unavailable,
        O::Failed,
    ];
    let names = [
        "Read",
        "Missing",
        "Unsafe",
        "UnsafePath",
        "ParentMissing",
        "ParentNotDirectory",
        "TooLarge",
        "Changed",
        "PermissionDenied",
        "Unsupported",
        "Cancelled",
        "Unavailable",
        "Failed",
    ];
    assert_eq!(all.len(), 13);
    for (outcome, name) in all.iter().zip(names) {
        let rendered = format!("{outcome:?}");
        assert!(
            rendered.starts_with(name),
            "{rendered} should start with {name}"
        );
        assert!(!rendered.contains("Unconfirmed"));
        assert!(!rendered.contains("Replaced"));
        assert!(!rendered.contains("Overwritten"));
        assert!(!rendered.contains("Saved"));
        assert!(!rendered.contains("private-sentinel"));
    }
}

struct CountingReadPort {
    calls: AtomicUsize,
}

impl SelectedFileReadPort for CountingReadPort {
    fn read_existing_file(&self, request: &SelectedFileReadRequest, cancel: &CancelFlag) -> O {
        assert_eq!(request.attempt(), 17);
        assert_eq!(request.target().leaf_str(), "note.mdx");
        self.calls.fetch_add(1, Ordering::SeqCst);
        if cancel.is_cancelled() {
            O::Cancelled
        } else {
            O::Read(snapshot(b"body".to_vec()))
        }
    }
}

#[test]
fn read_port_is_shared_send_sync_and_uses_cancel_flag() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}
    assert_send_sync::<dyn SelectedFileReadPort>();
    let concrete = Arc::new(CountingReadPort {
        calls: AtomicUsize::new(0),
    });
    let port: Arc<dyn SelectedFileReadPort> = concrete.clone();
    let request = SelectedFileReadRequest::new(target(), 17).expect("request");
    let cancel = CancelFlag::new();
    assert!(matches!(
        port.read_existing_file(&request, &cancel),
        O::Read(_)
    ));
    cancel.cancel();
    assert_eq!(port.read_existing_file(&request, &cancel), O::Cancelled);
    assert_eq!(concrete.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn selected_file_read_source_contains_no_filesystem_or_process_io() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/selected_file_read.rs"
    ));
    for forbidden in [
        "std::fs",
        "std::process",
        "std::net",
        "std::os::unix::fs",
        "OpenOptions",
        "File::",
        "libc",
        "rustix",
        "unsafe",
    ] {
        assert!(
            !source.contains(forbidden),
            "selected_file_read.rs must not contain IO token {forbidden}"
        );
    }
    assert!(source.contains("pub trait SelectedFileReadPort: Send + Sync"));
}
