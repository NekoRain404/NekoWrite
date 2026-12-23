//! Service wiring contract through a forwarding port over the real Linux port:
//! exactly one `inspect` on the binding's own slot request and no commit bind.

use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use nekooffice_migration::migration_intent::{
    MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
};
use nekooffice_migration::persisted_intent::CommitPort;
use nekooffice_migration::reconciliation::{MigrationReviewOutcome, inspect_pending_migration};
use nekooffice_platform::LinuxMarkerSlotPort;

use super::support::*;

struct GuardedSlotPort<'a> {
    inner: LinuxMarkerSlotPort,
    expected: &'a MarkerSlotRequest,
    inspect_calls: AtomicUsize,
    bind_calls: AtomicUsize,
}

impl MarkerSlotPort for GuardedSlotPort<'_> {
    fn bind_commit_port(
        &self,
        _request: &MarkerSlotRequest,
    ) -> Result<Box<dyn CommitPort + Send>, MarkerSlotFailure> {
        self.bind_calls.fetch_add(1, Ordering::SeqCst);
        panic!("read-only review must never bind a commit port");
    }

    fn inspect(
        &self,
        request: &MarkerSlotRequest,
    ) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
        self.inspect_calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            request, self.expected,
            "service must inspect exactly binding.slot_request()"
        );
        self.inner.inspect(request)
    }
}

#[test]
fn service_inspects_bound_slot_once_and_never_binds_commit_port() {
    let fixture = Fixture::new("service-contract");
    let base = ascii_base(fixture.root());
    let binding = legacy_only_binding(&base);
    let marker = marker_path(&base);
    let bytes = matching_record_bytes(&binding);
    fs::write(&marker, bytes.as_slice()).expect("write matching marker");

    let port = GuardedSlotPort {
        inner: LinuxMarkerSlotPort::new(),
        expected: binding.slot_request(),
        inspect_calls: AtomicUsize::new(0),
        bind_calls: AtomicUsize::new(0),
    };
    let outcome = review_read_only(&fixture, &base, &marker, false, || {
        inspect_pending_migration(&binding, &port)
    });
    assert!(matches!(outcome, MigrationReviewOutcome::MatchesCurrent(_)));
    assert_eq!(port.inspect_calls.load(Ordering::SeqCst), 1);
    assert_eq!(port.bind_calls.load(Ordering::SeqCst), 0);
    assert_eq!(fs::read(&marker).expect("marker unchanged"), bytes);

    let raw_base = base.as_os_str().to_string_lossy().into_owned();
    let debug = format!("{binding:?}");
    assert!(!debug.contains(&raw_base));
    assert!(!debug.contains("dev.nekowite.app"));
    assert!(!debug.contains("nekooffice.migration"));
    let outcome_debug = format!("{outcome:?}");
    assert!(!outcome_debug.contains(&raw_base));
    assert!(!outcome_debug.contains("dev.nekowite.app"));
    assert!(!outcome_debug.contains("nekooffice.migration"));
}
