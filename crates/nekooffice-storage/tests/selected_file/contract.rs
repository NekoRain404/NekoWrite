use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use nekooffice_storage::selected_file::{
    CancelFlag, SelectedFilePort, SelectedFileTarget, SelectedFileWriteOutcome as O,
    SelectedFileWriteRequest,
};

fn request() -> SelectedFileWriteRequest {
    let target = SelectedFileTarget::new("/fixture/root/note.mdx").expect("valid target");
    SelectedFileWriteRequest::new(target, b"assembled copy bytes".to_vec(), 3)
        .expect("valid request")
}

struct CountingPort {
    calls: AtomicUsize,
}

impl SelectedFilePort for CountingPort {
    fn write_new_file(&self, request: &SelectedFileWriteRequest, cancel: &CancelFlag) -> O {
        assert_eq!(request.attempt(), 3);
        assert_eq!(request.bytes(), b"assembled copy bytes");
        assert_eq!(request.target().leaf_str(), "note.mdx");
        self.calls.fetch_add(1, Ordering::SeqCst);
        if cancel.is_cancelled() {
            O::Cancelled
        } else {
            O::Created
        }
    }
}

#[test]
fn outcomes_are_a_finite_payload_free_enumeration() {
    let all = [
        O::Created,
        O::TargetExists,
        O::TargetConflict,
        O::Cancelled,
        O::Failed,
        O::Unconfirmed,
        O::ParentMissing,
        O::ParentNotDirectory,
        O::UnsafePath,
        O::PermissionDenied,
        O::Unsupported,
        O::Unavailable,
    ];
    let names = [
        "Created",
        "TargetExists",
        "TargetConflict",
        "Cancelled",
        "Failed",
        "Unconfirmed",
        "ParentMissing",
        "ParentNotDirectory",
        "UnsafePath",
        "PermissionDenied",
        "Unsupported",
        "Unavailable",
    ];
    assert_eq!(all.len(), 12);
    for (outcome, name) in all.iter().zip(names) {
        assert_eq!(format!("{outcome:?}"), name);
        assert_eq!(outcome.to_string(), name);
        let copied: O = *outcome;
        assert_eq!(copied, *outcome);
        assert!(!format!("{outcome:?}").contains('/'));
        assert!(!outcome.to_string().contains("note"));
    }
}

#[test]
fn port_is_send_sync_by_shared_ref_and_uses_the_pure_cancel_flag() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}
    assert_send_sync::<dyn SelectedFilePort>();

    let concrete = Arc::new(CountingPort {
        calls: AtomicUsize::new(0),
    });
    let port: Arc<dyn SelectedFilePort> = concrete.clone();
    let request = request();
    let cancel = CancelFlag::new();
    assert_eq!(port.write_new_file(&request, &cancel), O::Created);

    let cancelled = CancelFlag::new();
    let remote = cancelled.clone();
    let port_thread = port.clone();
    let request_thread = request.clone();
    let handle = thread::spawn(move || {
        remote.cancel();
        port_thread.write_new_file(&request_thread, &cancelled)
    });
    assert_eq!(handle.join().expect("port worker"), O::Cancelled);

    let fresh_flag = CancelFlag::new();
    assert!(!fresh_flag.is_cancelled());
    assert_eq!(port.write_new_file(&request, &fresh_flag), O::Created);
    assert_eq!(concrete.calls.load(Ordering::SeqCst), 3);
}

#[test]
fn selected_file_source_contains_no_filesystem_or_process_io() {
    let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/selected_file.rs"));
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
            "selected_file.rs must not contain IO token {forbidden}"
        );
    }
    assert!(source.contains("pub trait SelectedFilePort: Send + Sync"));
    assert!(source.contains("pub const MAX_SELECTED_FILE_BYTES: usize = 8_388_608;"));
}
