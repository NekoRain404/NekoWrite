//! NKO-101/102/103 baseline capture and read-only existing-file precheck
//! protocol. Pure DTO/port tests only; no filesystem IO is exercised.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nekooffice_storage::existing_file::{
    ExistingFileCheckOutcome as O, ExistingFileCheckPort, ExistingFileCheckRequest,
    ExistingFileCheckRequestError as E, MAX_EXISTING_FILE_BYTES,
};
use nekooffice_storage::selected_file::{
    CancelFlag, CreatedFileBaseline, CreatedFileBaselineError as B, SelectedFileCreation,
    SelectedFilePort, SelectedFileTarget, SelectedFileWriteOutcome as W, SelectedFileWriteRequest,
};
use nekooffice_storage::{Fingerprint, TargetIdentity};

fn target() -> SelectedFileTarget {
    SelectedFileTarget::new("/fixture/private-sentinel/note.mdx").expect("valid target")
}

fn request() -> SelectedFileWriteRequest {
    SelectedFileWriteRequest::new(target(), b"private-sentinel-bytes".to_vec(), 9)
        .expect("valid request")
}

fn baseline() -> CreatedFileBaseline {
    CreatedFileBaseline::new(
        TargetIdentity("linux:dev=1:ino=2".to_owned()),
        Fingerprint("private-sentinel-fingerprint".to_owned()),
    )
    .expect("valid baseline")
}

#[test]
fn created_baseline_rejects_empty_parts_and_keeps_safe_debug() {
    assert_eq!(
        CreatedFileBaseline::new(TargetIdentity(String::new()), Fingerprint("fp".into())).err(),
        Some(B::EmptyIdentity)
    );
    assert_eq!(
        CreatedFileBaseline::new(TargetIdentity("id".into()), Fingerprint(String::new())).err(),
        Some(B::EmptyContent)
    );
    let baseline = baseline();
    assert_eq!(
        baseline.identity(),
        &TargetIdentity("linux:dev=1:ino=2".to_owned())
    );
    assert_eq!(
        baseline.content(),
        &Fingerprint("private-sentinel-fingerprint".to_owned())
    );
    assert_eq!(baseline.clone(), baseline);
    let debug = format!("{baseline:?}");
    assert!(!debug.contains("private-sentinel"));
    assert!(!debug.contains("dev=1"));
    assert!(!debug.contains("ino=2"));
}

#[test]
fn selected_file_creation_has_only_created_with_baseline_or_not_created() {
    let created = SelectedFileCreation::created(baseline());
    assert_eq!(created.created_baseline(), Some(&baseline()));
    assert_eq!(created.not_created_outcome(), None);
    let debug = format!("{created:?}");
    assert!(!debug.contains("private-sentinel"));

    for outcome in [
        W::TargetExists,
        W::TargetConflict,
        W::Cancelled,
        W::Failed,
        W::Unconfirmed,
        W::ParentMissing,
        W::ParentNotDirectory,
        W::UnsafePath,
        W::PermissionDenied,
        W::Unsupported,
        W::Unavailable,
    ] {
        let creation = SelectedFileCreation::not_created(outcome);
        assert_eq!(creation.created_baseline(), None);
        assert_eq!(creation.not_created_outcome(), Some(outcome));
    }

    let malformed = SelectedFileCreation::not_created(W::Created);
    assert_eq!(malformed.created_baseline(), None);
    assert_eq!(malformed.not_created_outcome(), Some(W::Unconfirmed));
}

struct OldPort {
    calls: AtomicUsize,
}

impl SelectedFilePort for OldPort {
    fn write_new_file(&self, _request: &SelectedFileWriteRequest, _cancel: &CancelFlag) -> W {
        self.calls.fetch_add(1, Ordering::SeqCst);
        W::Created
    }
}

#[test]
fn old_port_default_baseline_method_fails_closed_without_forging_baseline() {
    let port = OldPort {
        calls: AtomicUsize::new(0),
    };
    let cancel = CancelFlag::new();
    let creation = port.write_new_file_with_baseline(&request(), &cancel);
    assert_eq!(creation.created_baseline(), None);
    assert_eq!(creation.not_created_outcome(), Some(W::Unavailable));
    assert_eq!(port.calls.load(Ordering::SeqCst), 0);
    assert_eq!(port.write_new_file(&request(), &cancel), W::Created);
    assert_eq!(port.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn existing_request_enforces_attempt_and_never_debugs_path_or_baseline() {
    assert_eq!(
        ExistingFileCheckRequest::new(target(), baseline(), 0).err(),
        Some(E::ZeroAttempt)
    );
    let request = ExistingFileCheckRequest::new(target(), baseline(), 17).expect("valid request");
    assert_eq!(request.target(), &target());
    assert_eq!(request.baseline(), &baseline());
    assert_eq!(request.attempt(), 17);
    let debug = format!("{request:?}");
    assert!(debug.contains("attempt=17"));
    assert!(debug.contains("target_len="));
    assert!(!debug.contains("private-sentinel"));
    assert!(!debug.contains("note.mdx"));
    assert!(!debug.contains("dev=1"));
    assert!(!debug.contains("ino=2"));
    assert!(!debug.contains("fingerprint"));
    let error = format!("{:?} {}", E::ZeroAttempt, E::ZeroAttempt);
    assert!(!error.contains("private-sentinel"));
}

#[test]
fn existing_outcomes_are_finite_and_have_no_replaced_or_unconfirmed() {
    let all = [
        O::MatchesBaseline,
        O::Changed,
        O::Missing,
        O::Unsafe,
        O::ParentMissing,
        O::ParentNotDirectory,
        O::UnsafePath,
        O::PermissionDenied,
        O::Unsupported,
        O::Unavailable,
        O::Cancelled,
        O::Failed,
    ];
    let names = [
        "MatchesBaseline",
        "Changed",
        "Missing",
        "Unsafe",
        "ParentMissing",
        "ParentNotDirectory",
        "UnsafePath",
        "PermissionDenied",
        "Unsupported",
        "Unavailable",
        "Cancelled",
        "Failed",
    ];
    assert_eq!(all.len(), 12);
    assert_eq!(MAX_EXISTING_FILE_BYTES, 8_388_608);
    for (outcome, name) in all.iter().zip(names) {
        assert_eq!(format!("{outcome:?}"), name);
        assert_eq!(outcome.to_string(), name);
        assert!(!format!("{outcome:?}").contains("Replaced"));
        assert!(!format!("{outcome:?}").contains("Unconfirmed"));
        let copied = *outcome;
        assert_eq!(copied, *outcome);
    }
}

struct CountingCheckPort {
    calls: AtomicUsize,
}

impl ExistingFileCheckPort for CountingCheckPort {
    fn check_existing(&self, request: &ExistingFileCheckRequest, cancel: &CancelFlag) -> O {
        assert_eq!(request.attempt(), 17);
        assert_eq!(request.baseline(), &baseline());
        assert_eq!(request.target().leaf_str(), "note.mdx");
        self.calls.fetch_add(1, Ordering::SeqCst);
        if cancel.is_cancelled() {
            O::Cancelled
        } else {
            O::MatchesBaseline
        }
    }
}

#[test]
fn existing_check_port_is_shared_send_sync_and_uses_cancel_flag() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}
    assert_send_sync::<dyn ExistingFileCheckPort>();
    let concrete = Arc::new(CountingCheckPort {
        calls: AtomicUsize::new(0),
    });
    let port: Arc<dyn ExistingFileCheckPort> = concrete.clone();
    let request = ExistingFileCheckRequest::new(target(), baseline(), 17).expect("request");
    let cancel = CancelFlag::new();
    assert_eq!(port.check_existing(&request, &cancel), O::MatchesBaseline);
    cancel.cancel();
    assert_eq!(port.check_existing(&request, &cancel), O::Cancelled);
    assert_eq!(concrete.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn existing_file_source_contains_no_filesystem_or_process_io() {
    let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/existing_file.rs"));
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
            "existing_file.rs must not contain IO token {forbidden}"
        );
    }
    assert!(source.contains("pub trait ExistingFileCheckPort: Send + Sync"));
    assert!(source.contains("pub const MAX_EXISTING_FILE_BYTES: usize = 8_388_608;"));
}
