use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::root_session::{HistoryAccess, HistoryGuard};
use nekooffice_migration::fresh_root::FreshRootRequest;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::save_history::{HistoryRootEpoch, SaveHistoryPort};
use nekooffice_platform::{
    LinuxExistingFilePort, LinuxExistingFileReplacePort, LinuxSelectedFilePort,
    LinuxSelectedFileReadPort, LinuxVerifiedRootPort, VerificationGeneration, VerifiedRoot,
    VerifiedRootOutcome, VerifiedRootPort,
};
use nsh_testing::Headless;

use crate::{editor_text, present, view_text, wait_text};

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

struct RealAccess {
    root: Arc<VerifiedRoot>,
}

struct RealGuard {
    port: Box<dyn SaveHistoryPort>,
    epoch: HistoryRootEpoch,
}

impl HistoryGuard for RealGuard {
    fn port(&self) -> &dyn SaveHistoryPort {
        self.port.as_ref()
    }

    fn root_epoch(&self) -> HistoryRootEpoch {
        self.epoch
    }
}

impl HistoryAccess for RealAccess {
    fn acquire(&self) -> Option<Box<dyn HistoryGuard>> {
        let epoch = HistoryRootEpoch::new(self.root.generation().get())?;
        let port = self.root.save_history_port().ok()?;
        Some(Box::new(RealGuard { port, epoch }))
    }
}

fn fixture_root() -> (PathBuf, PathBuf, Arc<VerifiedRoot>) {
    let raw = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target")
        .join("nko-history-real-integration");
    std::fs::create_dir_all(&raw).expect("base dir");
    let base = std::fs::canonicalize(raw).expect("canonical");
    let case = base.join(format!(
        "case-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&case).expect("case dir");
    std::fs::set_permissions(&case, std::fs::Permissions::from_mode(0o700)).expect("mode");
    let target = case.join("nekooffice");
    let raw = target.as_os_str().as_encoded_bytes();
    let mut record = Vec::with_capacity(16 + raw.len());
    record.extend_from_slice(b"NKOROOT\0");
    record.extend_from_slice(&1u16.to_be_bytes());
    record.push(1);
    record.push(0);
    record.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    record.extend_from_slice(raw);
    let request = FreshRootRequest::new(
        case.as_os_str().to_os_string(),
        OsString::from("nekooffice"),
        OsString::from("dev.nekowite.app"),
        OsString::from("nekooffice.migration"),
        record,
    )
    .expect("request");
    let generation = VerificationGeneration::new(1).expect("gen");
    let root = match LinuxVerifiedRootPort::new().create_fresh(
        &request,
        generation,
        &nekooffice_migration::fresh_root::CancelFlag::new(),
    ) {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("unexpected root: {other:?}"),
    };
    let path = case.join("note.md");
    std::fs::write(&path, b"v1").expect("write");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("file mode");
    (case, path, Arc::new(root))
}

fn start_real_app(path: &std::path::Path, root: Arc<VerifiedRoot>) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(Arc::new(LinuxSelectedFilePort::new()))
        .with_selected_file_read_port(Arc::new(LinuxSelectedFileReadPort::new()))
        .with_existing_file_port(Arc::new(LinuxExistingFilePort::new()))
        .with_existing_file_replace_port(Arc::new(LinuxExistingFileReplacePort::new()))
        .with_history_access(Arc::new(RealAccess { root }));
    let mut app = crate::start_with_props(props)?;
    app.wait_for("id:page-home")?;
    app.on_pick_paths(vec![path.to_path_buf()])?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    Ok(app)
}

#[test]
fn real_root_save_twice_list_restore_copy_and_new_tab_baseline() -> Result<(), String> {
    let (case, path, root) = fixture_root();
    let mut app = start_real_app(&path, root)?;
    app.clear("id:note-editor")?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("v2"))?;
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-status", "Saved to the file.")?;
    app.clear("id:note-editor")?;
    app.paste("id:note-editor", &nsh_core::PasteEvent::new("v3"))?;
    app.press("id:note-save")?;
    wait_text(&mut app, "id:note-save-status", "Saved to the file.")?;
    assert_eq!(std::fs::read(&path).expect("file"), b"v3");

    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-row-0")?;
    app.wait_for("id:note-save-history-row-1")?;
    app.press("id:note-save-history-row-0")?;
    let copy = case.join("restored.md");
    app.on_pick_save_path(Some(copy.clone()))?;
    app.press("id:note-save-history-restore")?;
    wait_text(
        &mut app,
        "id:bootstrap-status",
        "History version restored as a new copy and opened in a new tab.",
    )?;
    app.wait_for("id:note-tab-2")?;
    assert_eq!(editor_text(&app), "v1");
    assert_eq!(std::fs::read(&copy).expect("copy"), b"v1");
    assert_eq!(std::fs::read(&path).expect("original"), b"v3");
    assert_eq!(
        view_text(&app, "id:note-dirty-status"),
        "No unsaved changes (saved to file)."
    );
    assert!(app.screen().enabled("id:note-save-history")?);
    assert!(!present(&app, "id:note-save-history-panel")?);
    Ok(())
}

fn seed_pending(root: &Arc<VerifiedRoot>, path: &std::path::Path, candidate: &[u8]) {
    use nekooffice_platform::save_history::{
        HistoryCaptureOutcome, HistoryCaptureRequest, HistoryRootEpoch,
    };
    use nekooffice_platform::{
        CancelFlag, SelectedFileReadOutcome, SelectedFileReadPort, SelectedFileReadRequest,
        SelectedFileTarget,
    };
    let port = root.save_history_port().expect("history port");
    let target = SelectedFileTarget::new(path.as_os_str().to_os_string()).expect("target");
    let read_req = SelectedFileReadRequest::new(target.clone(), 1).expect("read req");
    let baseline =
        match LinuxSelectedFileReadPort::new().read_existing_file(&read_req, &CancelFlag::new()) {
            SelectedFileReadOutcome::Read(snapshot) => snapshot.baseline().clone(),
            other => panic!("read baseline: {other:?}"),
        };
    let request = HistoryCaptureRequest {
        root_epoch: HistoryRootEpoch::new(root.generation().get()).expect("epoch"),
        target,
        baseline,
        candidate_fingerprint: nekooffice_platform::history_content_fingerprint(candidate),
        attempt: 1,
        nonce: [33u8; 16],
        captured_at_ms: 1,
    };
    match port.capture_old_version(&request, &CancelFlag::new()) {
        HistoryCaptureOutcome::Staged(_) => {}
        other => panic!("seed pending: {other:?}"),
    }
}

#[test]
fn real_pending_fixture_restart_three_outcomes() -> Result<(), String> {
    // 1. Pending old baseline on restart: reconcile removes it, list is empty.
    let (case, path, root) = fixture_root();
    let _ = case;
    seed_pending(&root, &path, b"never-published");
    let mut app = start_real_app(&path, root)?;
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-panel")?;
    wait_text(
        &mut app,
        "id:note-save-history-empty",
        "No saved versions for this file yet.",
    )?;

    // 2. Pending candidate on restart: current content matches candidate -> ordinary.
    let (_case, path, root) = fixture_root();
    seed_pending(&root, &path, b"v2");
    std::fs::write(&path, b"v2").expect("write v2");
    let mut app = start_real_app(&path, root)?;
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-row-0")?;
    assert!(!present(&app, "id:note-save-history-row-state-0")?);

    // 3. Ambiguous pending on restart: protected unreconciled row remains.
    let (_case, path, root) = fixture_root();
    seed_pending(&root, &path, b"candidate-never-seen");
    std::fs::write(&path, b"third").expect("write third");
    let mut app = start_real_app(&path, root)?;
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-row-0")?;
    wait_text(
        &mut app,
        "id:note-save-history-row-state-0",
        "Unreconciled — kept for safety",
    )?;
    Ok(())
}
