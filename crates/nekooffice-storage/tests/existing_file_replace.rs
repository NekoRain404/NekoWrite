//! NKO-101/102/103/106/119 guarded existing-file replacement request/port
//! protocol. Pure DTO/default-port tests only; no filesystem IO is exercised.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nekooffice_storage::existing_file_replace::{
    ExistingFileReplaceOutcome as O, ExistingFileReplacePort, ExistingFileReplaceRequest,
    ExistingFileReplaceRequestError as E, MAX_EXISTING_FILE_REPLACE_BYTES,
};
use nekooffice_storage::selected_file::{CancelFlag, CreatedFileBaseline, SelectedFileTarget};
use nekooffice_storage::{Fingerprint, TargetIdentity};

fn target() -> SelectedFileTarget {
    SelectedFileTarget::new("/fixture/private-sentinel/note.mdx").expect("valid target")
}

fn baseline() -> CreatedFileBaseline {
    CreatedFileBaseline::new(
        TargetIdentity("linux:dev=1:ino=2:private-sentinel".to_owned()),
        Fingerprint("private-sentinel-fingerprint".to_owned()),
    )
    .expect("valid baseline")
}

fn request_with(bytes: Vec<u8>) -> ExistingFileReplaceRequest {
    ExistingFileReplaceRequest::new(target(), baseline(), bytes, 9).expect("valid request")
}

#[test]
fn request_enforces_attempt_and_exact_8mib_boundary() {
    assert_eq!(MAX_EXISTING_FILE_REPLACE_BYTES, 8_388_608);
    assert_eq!(
        ExistingFileReplaceRequest::new(target(), baseline(), Vec::new(), 0).err(),
        Some(E::AttemptZero)
    );
    let empty = ExistingFileReplaceRequest::new(target(), baseline(), Vec::new(), 1)
        .expect("empty candidate is valid");
    assert!(empty.bytes().is_empty());
    assert_eq!(empty.bytes(), b"");
    assert!(
        empty
            .target()
            .as_os_str()
            .as_encoded_bytes()
            .ends_with(b"note.mdx")
    );

    let over = vec![0u8; MAX_EXISTING_FILE_REPLACE_BYTES + 1];
    assert_eq!(
        ExistingFileReplaceRequest::new(target(), baseline(), over, 1).err(),
        Some(E::TooLarge)
    );
    let exact_bytes = vec![b'x'; MAX_EXISTING_FILE_REPLACE_BYTES];
    let exact = ExistingFileReplaceRequest::new(target(), baseline(), exact_bytes.clone(), 7)
        .expect("exact 8MiB candidate is valid");
    assert_eq!(exact.bytes().len(), 8_388_608);
    assert_eq!(exact.bytes(), exact_bytes.as_slice());
    assert_eq!(exact.attempt(), 7);
}

#[test]
fn request_getters_clone_and_debug_never_leak_private_values() {
    let request = request_with(b"private-sentinel-body".to_vec());
    assert_eq!(request.target(), &target());
    assert_eq!(request.baseline(), &baseline());
    assert_eq!(request.bytes(), b"private-sentinel-body");
    assert_eq!(request.attempt(), 9);
    assert_eq!(request.clone(), request);

    let debug = format!("{request:?}");
    assert!(debug.starts_with("ExistingFileReplaceRequest("));
    assert!(debug.contains("attempt=9"));
    assert!(debug.contains("target_len="));
    assert!(debug.contains("baseline_identity_len="));
    assert!(debug.contains("baseline_content_len="));
    assert!(debug.contains("bytes_len=21"));
    for secret in [
        "private-sentinel",
        "note.mdx",
        "dev=1",
        "ino=2",
        "fingerprint",
    ] {
        assert!(!debug.contains(secret), "request Debug leaked {secret}");
    }
    let error = format!("{:?} {} {}", E::AttemptZero, E::AttemptZero, E::TooLarge);
    assert!(!error.contains("private-sentinel"));
    assert_eq!(E::AttemptZero.to_string(), "AttemptZero");
    assert_eq!(E::TooLarge.to_string(), "TooLarge");
}

#[test]
fn outcomes_cover_all_finite_results_and_sanitize_replaced_debug() {
    let baseline = baseline();
    let replaced = O::Replaced {
        baseline: baseline.clone(),
    };
    assert_eq!(
        replaced,
        O::Replaced {
            baseline: baseline.clone()
        }
    );
    assert_eq!(replaced.clone(), replaced);
    assert_ne!(replaced, O::Unknown);
    match &replaced {
        O::Replaced { baseline: seen } => assert_eq!(seen, &baseline),
        O::Unknown => panic!("Replaced must stay Replaced"),
        _ => panic!("unexpected variant"),
    }
    let debug = format!("{replaced:?}");
    assert!(debug.contains("Replaced"));
    assert!(debug.contains("identity_len="));
    assert!(debug.contains("content_len="));
    for secret in [
        "private-sentinel",
        "dev=1",
        "ino=2",
        "fingerprint",
        "note.mdx",
    ] {
        assert!(!debug.contains(secret), "outcome Debug leaked {secret}");
    }

    let all = [
        O::Changed,
        O::Missing,
        O::Unsafe,
        O::UnsafeMetadata,
        O::UnsafeParent,
        O::ParentMissing,
        O::ParentNotDirectory,
        O::UnsafePath,
        O::PermissionDenied,
        O::Unsupported,
        O::Unavailable,
        O::Cancelled,
        O::RecoveryFailed,
        O::StageFailed,
        O::Failed,
        O::Unknown,
    ];
    let names = [
        "Changed",
        "Missing",
        "Unsafe",
        "UnsafeMetadata",
        "UnsafeParent",
        "ParentMissing",
        "ParentNotDirectory",
        "UnsafePath",
        "PermissionDenied",
        "Unsupported",
        "Unavailable",
        "Cancelled",
        "RecoveryFailed",
        "StageFailed",
        "Failed",
        "Unknown",
    ];
    assert_eq!(all.len(), 16);
    for (outcome, name) in all.iter().zip(names) {
        assert_eq!(format!("{outcome:?}"), name);
        assert_eq!(outcome.to_string(), name);
        assert!(!format!("{outcome:?}").contains("baseline"));
        assert_eq!(&outcome.clone(), outcome);
        assert!(!format!("{outcome:?}").contains("private-sentinel"));
    }
}

struct DefaultReplacePort;

impl ExistingFileReplacePort for DefaultReplacePort {}

struct ObservingPort {
    calls: AtomicBool,
}

impl ExistingFileReplacePort for ObservingPort {
    fn replace_existing(&self, request: &ExistingFileReplaceRequest, cancel: &CancelFlag) -> O {
        assert_eq!(request.attempt(), 9);
        assert_eq!(request.bytes(), b"private-sentinel-body");
        self.calls.store(true, Ordering::SeqCst);
        if cancel.is_cancelled() {
            O::Cancelled
        } else {
            O::Replaced {
                baseline: baseline(),
            }
        }
    }
}

#[test]
fn replace_port_is_send_sync_and_default_fails_closed_unavailable() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}
    assert_send_sync::<dyn ExistingFileReplacePort>();
    assert_send_sync::<ExistingFileReplaceRequest>();

    let port = DefaultReplacePort;
    let request = request_with(b"private-sentinel-body".to_vec());
    let cancel = CancelFlag::new();
    assert_eq!(port.replace_existing(&request, &cancel), O::Unavailable);
    cancel.cancel();
    assert_eq!(port.replace_existing(&request, &cancel), O::Unavailable);

    let shared: Arc<dyn ExistingFileReplacePort> = Arc::new(DefaultReplacePort);
    assert_eq!(shared.replace_existing(&request, &cancel), O::Unavailable);

    let observing = Arc::new(ObservingPort {
        calls: AtomicBool::new(false),
    });
    let port: Arc<dyn ExistingFileReplacePort> = observing.clone();
    assert_eq!(
        port.replace_existing(&request, &CancelFlag::new()),
        O::Replaced {
            baseline: baseline()
        }
    );
    assert!(observing.calls.load(Ordering::SeqCst));
    assert_eq!(port.replace_existing(&request, &cancel), O::Cancelled);
}

#[test]
fn replace_module_contains_no_io_or_second_baseline_type() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/existing_file_replace.rs"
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
            "existing_file_replace.rs must not contain IO token {forbidden}"
        );
    }
    assert!(source.contains("pub const MAX_EXISTING_FILE_REPLACE_BYTES: usize = 8_388_608;"));
    assert!(source.contains("pub trait ExistingFileReplacePort: Send + Sync"));
    assert!(source.contains("ExistingFileReplaceOutcome::Unavailable"));
    assert!(!source.contains("struct ExistingFileReplaceBaseline"));
}
