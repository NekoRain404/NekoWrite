use nekooffice_migration::fresh_root::{
    CancelFlag, FreshRootCreateOutcome as C, FreshRootEntry, FreshRootError,
    FreshRootObserveOutcome as O, FreshRootPort, FreshRootRecordFile, FreshRootRefusal,
    FreshRootRequest, MAX_ROOT_RECORD_BYTES, MAX_ROOT_RECORD_READ_BYTES,
};
use std::ffi::OsStr;
use std::sync::Arc;
struct BoundaryPort;
impl FreshRootPort for BoundaryPort {
    fn create(&self, request: &FreshRootRequest, cancel: &CancelFlag) -> C {
        assert_eq!(request.target_leaf(), OsStr::new("nekooffice"));
        if cancel.is_cancelled() {
            C::RefusedNoChange(FreshRootRefusal::Cancelled)
        } else {
            C::Indeterminate
        }
    }
    fn observe(&self, request: &FreshRootRequest) -> O {
        assert_eq!(request.target_leaf(), OsStr::new("nekooffice"));
        O::Indeterminate
    }
}
#[test]
fn cancel_flag_is_cloneable_shared_and_independent_when_new() {
    let flag = CancelFlag::new();
    let clone = flag.clone();
    assert!(!flag.is_cancelled());
    clone.cancel();
    assert!(flag.is_cancelled() && clone.is_cancelled());
    let other = CancelFlag::new();
    assert!(!other.is_cancelled());
    other.cancel();
    assert!(other.is_cancelled());
    let shared = CancelFlag::new();
    let remote = shared.clone();
    std::thread::spawn(move || remote.cancel())
        .join()
        .expect("canceller");
    assert!(shared.is_cancelled());
}
#[test]
fn port_uses_shared_references_and_reads_cancel_at_command_boundary() {
    fn send_sync<T: Send + Sync + ?Sized>() {}
    send_sync::<dyn FreshRootPort>();
    let port: Arc<dyn FreshRootPort> = Arc::new(BoundaryPort);
    let req = FreshRootRequest::new(
        "/fixture-root/base",
        "nekooffice",
        "dev.nekowite.app",
        "nekooffice.migration",
        b"record".to_vec(),
    )
    .expect("valid");
    let flag = CancelFlag::new();
    let result = port.create(&req, &flag);
    assert_eq!(result, C::Indeterminate);
    let cancelled = flag.clone();
    cancelled.cancel();
    let result = port.create(&req, &flag);
    assert_eq!(result, C::RefusedNoChange(FreshRootRefusal::Cancelled));
    let result = port.observe(&req);
    assert_eq!(result, O::Indeterminate);
}
#[test]
fn record_file_and_entry_bounds_are_enforced_without_raw_debug() {
    let over = vec![0u8; MAX_ROOT_RECORD_READ_BYTES + 1];
    let err = FreshRootRecordFile::new(true, over).unwrap_err();
    assert_eq!(err, FreshRootError::RecordTooLong);
    let max = vec![0u8; MAX_ROOT_RECORD_READ_BYTES];
    assert!(FreshRootRecordFile::new(false, max).is_ok());
    let entry = FreshRootEntry::new("private-sentinel-entry").expect("valid");
    assert!(!format!("{entry:?}").contains("private-sentinel"));
    assert_eq!(
        FreshRootEntry::new("..").unwrap_err(),
        FreshRootError::ParentDirectory
    );
    let req = FreshRootRequest::new(
        "/private-sentinel-base",
        "nekooffice",
        "dev.nekowite.app",
        "nekooffice.migration",
        b"private-sentinel-record".to_vec(),
    )
    .expect("valid");
    assert_eq!(req.record_bytes(), b"private-sentinel-record");
    assert_eq!(req.max_record_read_bytes(), MAX_ROOT_RECORD_READ_BYTES);
    assert_eq!(req.max_record_read_bytes(), 4113);
    assert!(!format!("{req:?}").contains("private-sentinel"));
    let file = FreshRootRecordFile::new(true, b"private-sentinel-bytes".to_vec()).expect("ok");
    assert!(!format!("{file:?}").contains("private-sentinel"));
    let empty = FreshRootRequest::new("/b", "n", "g1", "g2", Vec::new()).unwrap_err();
    assert_eq!(empty, FreshRootError::RecordEmpty);
    let ok = FreshRootRequest::new("/b", "n", "g1", "g2", vec![1u8; MAX_ROOT_RECORD_BYTES]);
    assert_eq!(ok.expect("4112").record_bytes().len(), 4112);
    let long = vec![1u8; MAX_ROOT_RECORD_BYTES + 1];
    let err = FreshRootRequest::new("/b", "n", "g1", "g2", long).unwrap_err();
    assert_eq!(err, FreshRootError::RecordTooLong);
    assert_eq!(
        format!("{:?}", FreshRootRefusal::BaseMissing),
        "BaseMissing"
    );
}
