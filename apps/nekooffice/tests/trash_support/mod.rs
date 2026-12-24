//! Shared app-level trash fixtures, root authorization and scripted ports.

#![allow(dead_code)]

mod scripted;
#[allow(unused_imports)]
pub use scripted::{RetireMode, ScriptedRealProvider};

use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_app::startup_migration::root_session::{HistoryAccess, HistoryGuard, TrashProvider};
use nekooffice_migration::fresh_root::{CancelFlag, FreshRootRequest, RootRecord};
use nekooffice_migration::{
    CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupEnvironment, StartupPlan,
    plan_from_environment,
};
use nekooffice_platform::save_history::{
    HistoryBindingId, HistoryCaptureOutcome, HistoryCaptureRequest, HistoryCleanupOutcome,
    HistoryConfirmOutcome, HistoryConfirmRequest, HistoryDiscardRequest, HistoryDocumentKey,
    HistoryListOutcome, HistoryListRequest, HistoryPathKey, HistoryProtectOutcome,
    HistoryProtectRequest, HistoryReadOutcome, HistoryReadRequest, HistoryReconcileOutcome,
    HistoryReconcileRequest, HistoryRootEpoch, HistoryVersionId, HistoryVersionSummary,
    SaveHistoryPort, StagedHistory,
};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nekooffice_platform::trash::{
    TrashCaptureOutcome, TrashCaptureRequest, TrashCaptured, TrashDeleteOutcome, TrashEntryInfo,
    TrashListOutcome, TrashPort, TrashRecoverOutcome, TrashRefusal, TrashRestoreOutcome,
    TrashRetireOutcome, TrashRootEpoch, TrashState,
};
use nekooffice_platform::{
    LinuxExistingFilePort, LinuxExistingFileReplacePort, LinuxSelectedFilePort,
    LinuxSelectedFileReadPort, LinuxVerifiedRootPort, SelectedFileTarget, VerificationGeneration,
    VerifiedRoot, VerifiedRootOutcome, VerifiedRootPort,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

static NEXT: AtomicU64 = AtomicU64::new(0);

pub struct FixedEnglishLocale;

impl SystemLocalePort for FixedEnglishLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse("en").expect("tag"),
        ])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

pub struct Gate {
    state: Mutex<(bool, bool)>,
    ready: Condvar,
}

impl Gate {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((false, false)),
            ready: Condvar::new(),
        })
    }

    pub fn enter_and_wait(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.0 = true;
        self.ready.notify_all();
        while !state.1 {
            state = self.ready.wait(state).expect("gate wait");
        }
    }

    pub fn release(&self) {
        let mut state = self.state.lock().expect("gate lock");
        state.1 = true;
        self.ready.notify_all();
    }

    pub fn wait_entered(&self, timeout: Duration) -> bool {
        let mut state = self.state.lock().expect("gate lock");
        let deadline = Instant::now() + timeout;
        while !state.0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (guard, result) = self.ready.wait_timeout(state, left).expect("gate wait");
            state = guard;
            if result.timed_out() && !state.0 {
                return false;
            }
        }
        true
    }
}

pub struct FsProbe;

impl RootProbe for FsProbe {
    fn probe(&self, root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        let path = Path::new(root.as_os_str());
        if path.exists() {
            Ok(RootPresence::PresentUnverified)
        } else {
            Ok(RootPresence::Absent)
        }
    }
}

pub fn fresh_base(tag: &str) -> PathBuf {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target/nko-trash-app");
    std::fs::create_dir_all(&base).expect("fixture base");
    let base = std::fs::canonicalize(base).expect("canonical base");
    let dir = base.join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("case dir");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("case mode");
    dir
}

pub fn plan_for_base(base: &Path) -> StartupPlan {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from(base)),
        home: None,
    });
    assert!(plan.configuration_failure.is_none());
    plan
}

fn request_for(base: &Path) -> FreshRootRequest {
    let target = base.join("nekooffice");
    let bytes = target.as_os_str().as_bytes().to_vec();
    let record = RootRecord::fresh_empty(bytes).expect("record").encode();
    FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        OsString::from("nekooffice"),
        OsString::from("dev.nekowite.app"),
        OsString::from("nekooffice.migration"),
        record,
    )
    .expect("request")
}

pub fn prepare_existing_root(base: &Path) {
    let outcome = LinuxVerifiedRootPort::new().create_fresh(
        &request_for(base),
        VerificationGeneration::new(1).expect("generation"),
        &CancelFlag::new(),
    );
    assert!(matches!(outcome, VerifiedRootOutcome::Authorized(_)));
}

pub fn root_path(base: &Path) -> PathBuf {
    base.join("nekooffice")
}

pub fn write_root_file(base: &Path, relative: &str, bytes: &[u8]) -> PathBuf {
    let path = root_path(base).join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent");
        let mut current = Some(parent);
        while let Some(dir) = current {
            if dir == root_path(base) || !dir.starts_with(root_path(base)) {
                break;
            }
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
                .expect("dir mode");
            current = dir.parent();
        }
    }
    std::fs::write(&path, bytes).expect("write root file");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("file mode");
    path
}

pub fn prepare_retired_entry(base: &Path, relative: &str, bytes: &[u8]) -> String {
    let outcome = LinuxVerifiedRootPort::new().verify_existing(
        &request_for(base),
        VerificationGeneration::new(1).expect("generation"),
        &CancelFlag::new(),
    );
    let root = match outcome {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("unexpected verify outcome: {other:?}"),
    };
    let path = write_root_file(base, relative, bytes);
    let target = SelectedFileTarget::new(path.into_os_string()).expect("target");
    let port = root.trash_port();
    let epoch = TrashRootEpoch::new(root.generation().get()).expect("epoch");
    let captured = match port.capture(
        TrashCaptureRequest {
            root_epoch: epoch,
            target,
            document_id: None,
        },
        &CancelFlag::new(),
    ) {
        TrashCaptureOutcome::Captured(captured) => captured,
        other => panic!("old capture failed: {other:?}"),
    };
    assert_eq!(
        port.retire(captured, &CancelFlag::new()),
        TrashRetireOutcome::Retired
    );
    match port.list(epoch) {
        TrashListOutcome::Listed(entries) => entries[0].id.clone(),
        other => panic!("old list failed: {other:?}"),
    }
}

pub fn start_app(
    base: &Path,
    provider: Option<Arc<dyn TrashProvider>>,
    history: Arc<dyn HistoryAccess>,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(FsProbe);
    let mut props = AppProps::new(plan_for_base(base), probe)
        .with_verified_root_port(Arc::new(LinuxVerifiedRootPort::new()))
        .with_verified_root_seeds(0, next_generation_seed())
        .with_selected_file_port(Arc::new(LinuxSelectedFilePort::new()))
        .with_selected_file_read_port(Arc::new(LinuxSelectedFileReadPort::new()))
        .with_existing_file_port(Arc::new(LinuxExistingFilePort::new()))
        .with_existing_file_replace_port(Arc::new(LinuxExistingFileReplacePort::new()))
        .with_history_access(history)
        .with_system_locale_port(Arc::new(FixedEnglishLocale));
    if let Some(provider) = provider {
        props = props.with_trash_provider(provider);
    }
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

fn next_generation_seed() -> u64 {
    static NEXT_GEN: AtomicU64 = AtomicU64::new(1_000_000);
    NEXT_GEN.fetch_add(1_000, Ordering::SeqCst)
}

pub fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

pub fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}

pub fn has_text(app: &Headless, text: &str) -> bool {
    app.screen().texts().contains(&text)
}

pub fn wait_until(
    app: &mut Headless,
    mut condition: impl FnMut(&Headless) -> bool,
    what: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if condition(app) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {what}; texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

pub fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected:?}"),
    )
}

pub fn wait_gone(app: &mut Headless, selector: &str) -> Result<(), String> {
    app.wait_for_gone(selector, Duration::from_secs(4))
}

pub fn authorize_existing_root(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    app.wait_for("id:verify-verified-root")?;
    app.press("id:verify-verified-root")?;
    app.wait_for("id:verified-root-confirm-panel")?;
    app.press("id:verified-root-confirm")?;
    app.wait_for("id:verified-root-result-panel")?;
    wait_text(app, "id:verified-root-result-kind", "authorized")?;
    app.press("id:verified-root-close")?;
    wait_gone(app, "id:verified-root-result-panel")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

pub fn open_disk_file(app: &mut Headless, path: &Path) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.on_pick_paths(vec![path.to_path_buf()])?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    Ok(())
}

pub fn open_trash_panel(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.press("id:trash-open")?;
    app.wait_for("id:trash-panel")?;
    Ok(())
}

pub fn go_home(app: &mut Headless) -> Result<(), String> {
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

pub fn paste_editor(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &nsh_core::PasteEvent::new(text))
}

pub fn replace_editor(app: &mut Headless, text: &str) -> Result<(), String> {
    app.clear("id:note-editor")?;
    paste_editor(app, text)
}

pub fn editor_text(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-editor")
        .expect("editor")
        .unwrap_or("")
        .to_owned()
}

pub fn entry_info(
    id: &str,
    name: &str,
    state: TrashState,
    can_restore: bool,
    can_delete: bool,
    attention: Option<&str>,
    quarantine: Option<&str>,
) -> TrashEntryInfo {
    TrashEntryInfo {
        id: id.to_owned(),
        display_name: name.to_owned(),
        original_parent: "docs".to_owned(),
        deleted_at_unix_secs: 1_700_000_000,
        size: 5,
        state,
        attention: attention.map(str::to_owned),
        quarantine_name: quarantine.map(str::to_owned),
        can_restore,
        can_delete,
    }
}

pub enum ListStep {
    Immediate(TrashListOutcome),
    Blocked {
        gate: Arc<Gate>,
        outcome: TrashListOutcome,
    },
}

pub enum RestoreStep {
    Immediate(TrashRestoreOutcome),
    Blocked {
        gate: Arc<Gate>,
        outcome: TrashRestoreOutcome,
    },
}

pub enum DeleteStep {
    Immediate(TrashDeleteOutcome),
    Blocked {
        gate: Arc<Gate>,
        outcome: TrashDeleteOutcome,
    },
}

#[derive(Default)]
struct PanelState {
    lists: VecDeque<ListStep>,
    restores: VecDeque<RestoreStep>,
    deletes: VecDeque<DeleteStep>,
    list_calls: usize,
    restore_calls: usize,
    delete_calls: usize,
}

#[derive(Clone)]
pub struct FakePanelProvider {
    state: Arc<Mutex<PanelState>>,
}

impl FakePanelProvider {
    pub fn new(lists: Vec<ListStep>, restores: Vec<RestoreStep>, deletes: Vec<DeleteStep>) -> Self {
        Self {
            state: Arc::new(Mutex::new(PanelState {
                lists: lists.into(),
                restores: restores.into(),
                deletes: deletes.into(),
                list_calls: 0,
                restore_calls: 0,
                delete_calls: 0,
            })),
        }
    }

    pub fn list_calls(&self) -> usize {
        self.state.lock().unwrap().list_calls
    }

    pub fn restore_calls(&self) -> usize {
        self.state.lock().unwrap().restore_calls
    }

    pub fn delete_calls(&self) -> usize {
        self.state.lock().unwrap().delete_calls
    }
}

impl TrashProvider for FakePanelProvider {
    fn open(&self, _root: &VerifiedRoot, _epoch: TrashRootEpoch) -> Option<Box<dyn TrashPort>> {
        Some(Box::new(FakePanelPort {
            state: Arc::clone(&self.state),
        }))
    }
}

struct FakePanelPort {
    state: Arc<Mutex<PanelState>>,
}

impl TrashPort for FakePanelPort {
    fn contains_target(&self, _target: &nekooffice_platform::SelectedFileTarget) -> bool {
        true
    }
    fn capture(&self, _request: TrashCaptureRequest, _cancel: &CancelFlag) -> TrashCaptureOutcome {
        TrashCaptureOutcome::Refused(TrashRefusal::Unavailable)
    }
    fn retire(&self, _captured: TrashCaptured, _cancel: &CancelFlag) -> TrashRetireOutcome {
        TrashRetireOutcome::Refused(TrashRefusal::Unavailable)
    }
    fn restore(
        &self,
        _entry_id: &str,
        _root_epoch: TrashRootEpoch,
        _cancel: &CancelFlag,
    ) -> TrashRestoreOutcome {
        let step = {
            let mut state = self.state.lock().unwrap();
            state.restore_calls += 1;
            state.restores.pop_front()
        };
        match step {
            Some(RestoreStep::Immediate(outcome)) => outcome,
            Some(RestoreStep::Blocked { gate, outcome }) => {
                gate.enter_and_wait();
                outcome
            }
            None => TrashRestoreOutcome::Restored {
                entry_id: "default".to_owned(),
            },
        }
    }
    fn delete_permanently(
        &self,
        _entry_id: &str,
        _root_epoch: TrashRootEpoch,
        _cancel: &CancelFlag,
    ) -> TrashDeleteOutcome {
        let step = {
            let mut state = self.state.lock().unwrap();
            state.delete_calls += 1;
            state.deletes.pop_front()
        };
        match step {
            Some(DeleteStep::Immediate(outcome)) => outcome,
            Some(DeleteStep::Blocked { gate, outcome }) => {
                gate.enter_and_wait();
                outcome
            }
            None => TrashDeleteOutcome::Deleted {
                entry_id: "default".to_owned(),
            },
        }
    }
    fn list(&self, _root_epoch: TrashRootEpoch) -> TrashListOutcome {
        let step = {
            let mut state = self.state.lock().unwrap();
            state.list_calls += 1;
            state.lists.pop_front()
        };
        match step {
            Some(ListStep::Immediate(outcome)) => outcome,
            Some(ListStep::Blocked { gate, outcome }) => {
                gate.enter_and_wait();
                outcome
            }
            None => TrashListOutcome::Listed(Vec::new()),
        }
    }
    fn recover(&self, _root_epoch: TrashRootEpoch) -> TrashRecoverOutcome {
        TrashRecoverOutcome::Recovered
    }
}

struct FakeHistory;

struct FakeHistoryGuard {
    history: FakeHistory,
}

impl HistoryGuard for FakeHistoryGuard {
    fn port(&self) -> &dyn SaveHistoryPort {
        &self.history
    }
    fn root_epoch(&self) -> HistoryRootEpoch {
        HistoryRootEpoch::new(1).expect("epoch")
    }
}

impl HistoryAccess for FakeHistory {
    fn acquire(&self) -> Option<Box<dyn HistoryGuard>> {
        Some(Box::new(FakeHistoryGuard {
            history: FakeHistory,
        }))
    }
}

impl SaveHistoryPort for FakeHistory {
    fn capture_old_version(
        &self,
        request: &HistoryCaptureRequest,
        _cancel: &CancelFlag,
    ) -> HistoryCaptureOutcome {
        HistoryCaptureOutcome::Staged(StagedHistory {
            document_key: HistoryDocumentKey::new("fake-doc").expect("doc"),
            path_key: HistoryPathKey::new("fake-path").expect("path"),
            binding_id: HistoryBindingId::new("fake-binding").expect("binding"),
            version_id: HistoryVersionId::new(
                "00000000000000000001-00000000000000000000000000000000",
            )
            .expect("version"),
            sequence: 1,
            old_fingerprint: request.baseline.content().clone(),
            candidate_fingerprint: request.candidate_fingerprint.clone(),
            bytes_len: 0,
            captured_at_ms: request.captured_at_ms,
            target: request.target.clone(),
        })
    }
    fn confirm_published(
        &self,
        _request: &HistoryConfirmRequest,
        _cancel: &CancelFlag,
    ) -> HistoryConfirmOutcome {
        HistoryConfirmOutcome::Committed { pruned: 0 }
    }
    fn discard_unpublished(
        &self,
        _request: &HistoryDiscardRequest,
        _cancel: &CancelFlag,
    ) -> HistoryCleanupOutcome {
        HistoryCleanupOutcome::Discarded
    }
    fn protect_unreconciled(
        &self,
        _request: &HistoryProtectRequest,
        _cancel: &CancelFlag,
    ) -> HistoryProtectOutcome {
        HistoryProtectOutcome::Protected
    }
    fn reconcile(
        &self,
        _request: &HistoryReconcileRequest,
        _cancel: &CancelFlag,
    ) -> HistoryReconcileOutcome {
        HistoryReconcileOutcome::Reconciled
    }
    fn list(&self, _request: &HistoryListRequest, _cancel: &CancelFlag) -> HistoryListOutcome {
        HistoryListOutcome::Listed(Vec::<HistoryVersionSummary>::new())
    }
    fn read_version(
        &self,
        _request: &HistoryReadRequest,
        _cancel: &CancelFlag,
    ) -> HistoryReadOutcome {
        HistoryReadOutcome::NotFound
    }
}

pub fn fake_history() -> Arc<dyn HistoryAccess> {
    Arc::new(FakeHistory)
}

pub fn only_entry_id(base: &Path) -> String {
    let entries = root_path(base).join("trash/v1/entries");
    let mut ids: Vec<String> = std::fs::read_dir(entries)
        .expect("entries dir")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    ids.sort();
    assert_eq!(ids.len(), 1, "expected one trash entry, got {ids:?}");
    ids.remove(0)
}
