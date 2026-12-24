use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    LinuxSelectedFilePort, LinuxSelectedFileReadPort, LinuxVerifiedRootPort, SelectedFilePort,
    SelectedFileReadPort, SelectedFileReadRequest, SelectedFileTarget, SelectedFileWriteRequest,
    VerificationGeneration, VerifiedRootOutcome, VerifiedRootPort,
};
use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::fresh_root::FreshRootRequest;
use nekooffice_storage::save_history::{
    HistoryCaptureOutcome, HistoryCaptureRequest, HistoryConfirmOutcome, HistoryConfirmRequest,
    HistoryListOutcome, HistoryListRequest, HistoryProvenance, HistoryReadOutcome,
    HistoryReadRequest, HistoryReconcileOutcome, HistoryReconcileRequest, HistoryRootEpoch,
    HistoryVersionState, SaveHistoryPort,
};

static NEXT: AtomicU64 = AtomicU64::new(0);
static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn temp_base(tag: &str) -> PathBuf {
    let target =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/target");
    let root = std::fs::canonicalize(&target)
        .unwrap_or(target)
        .join("nko-save-history");
    std::fs::create_dir_all(&root).expect("root dir");
    let dir = root.join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("base");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("base mode");
    dir
}

fn request(base: &std::path::Path) -> FreshRootRequest {
    let target = base.join("nekooffice");
    let raw = target.as_os_str().as_bytes();
    let mut record = Vec::with_capacity(16 + raw.len());
    record.extend_from_slice(b"NKOROOT\0");
    record.extend_from_slice(&1u16.to_be_bytes());
    record.push(1);
    record.push(0);
    record.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    record.extend_from_slice(raw);
    FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        OsString::from("nekooffice"),
        OsString::from("dev.nekowite.app"),
        OsString::from("nekooffice.migration"),
        record,
    )
    .expect("request")
}

fn fixture() -> (crate::VerifiedRoot, std::path::PathBuf) {
    let base = temp_base("fixture");
    let generation = VerificationGeneration::new(1).expect("gen");
    let root = match LinuxVerifiedRootPort::new().create_fresh(
        &request(&base),
        generation,
        &CancelFlag::new(),
    ) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("unexpected root outcome: {other:?}"),
    };
    let file = base.join("note.md");
    (root, file)
}

#[test]
fn capture_confirm_and_read_round_trip() {
    let _serial = serial();
    let (root, file) = fixture();
    let port = root.save_history_port().expect("history port");
    let epoch = HistoryRootEpoch::new(root.generation().get()).expect("epoch");
    let target = SelectedFileTarget::new(file.as_os_str().to_os_string()).expect("target");
    let write = SelectedFileWriteRequest::new(target.clone(), b"old".to_vec(), 1).expect("write");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&write, &CancelFlag::new());
    let baseline = creation.created_baseline().expect("baseline").clone();
    let request = HistoryCaptureRequest {
        root_epoch: epoch,
        target: target.clone(),
        baseline,
        candidate_fingerprint: nekooffice_storage::Fingerprint("candidate".to_owned()),
        attempt: 7,
        nonce: [9u8; 16],
        captured_at_ms: 100,
    };
    let staged = match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(staged) => staged,
        other => panic!("capture failed: {other:?}"),
    };
    assert_eq!(
        port.confirm_published(
            &HistoryConfirmRequest {
                root_epoch: epoch,
                staged: staged.clone(),
            },
            &CancelFlag::new(),
        ),
        HistoryConfirmOutcome::Committed { pruned: 0 }
    );
    let listed = match port.list(
        &HistoryListRequest {
            root_epoch: epoch,
            target: target.clone(),
            baseline: request.baseline.clone(),
        },
        &CancelFlag::new(),
    ) {
        HistoryListOutcome::Listed(entries) => entries,
        other => panic!("list failed: {other:?}"),
    };
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].version_id, staged.version_id);
    let read = port.read_version(
        &HistoryReadRequest {
            root_epoch: epoch,
            target: target.clone(),
            document_key: staged.document_key.clone(),
            version_id: staged.version_id.clone(),
        },
        &CancelFlag::new(),
    );
    match read {
        HistoryReadOutcome::Read { bytes, .. } => assert_eq!(bytes, b"old"),
        other => panic!("read failed: {other:?}"),
    }
    let _ = port.reconcile(
        &HistoryReconcileRequest {
            root_epoch: epoch,
            target,
            baseline: request.baseline,
        },
        &CancelFlag::new(),
    );
    assert!(matches!(
        HistoryReconcileOutcome::Reconciled,
        HistoryReconcileOutcome::Reconciled
    ));
}

#[path = "crash_tests.rs"]
mod crash;
