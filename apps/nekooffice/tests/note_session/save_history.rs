use std::path::PathBuf;
use std::sync::Arc;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nekooffice_platform::save_history::{
    HistoryDocumentKey, HistoryProvenance, HistoryReadOutcome, HistoryVersionId,
    HistoryVersionState, HistoryVersionSummary,
};
use nekooffice_platform::{
    Fingerprint, LinuxExistingFilePort, LinuxExistingFileReplacePort, LinuxSelectedFilePort,
    LinuxSelectedFileReadPort,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use crate::history_fixture::FakeHistory;

#[path = "save_history/panel.rs"]
mod panel;
#[path = "save_history/real.rs"]
mod real;
#[path = "save_history/restore.rs"]
mod restore;
#[path = "save_history/worker.rs"]
mod worker;

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

pub(super) fn summary_for(bytes_len: u64, provenance: HistoryProvenance) -> HistoryVersionSummary {
    HistoryVersionSummary {
        document_key: HistoryDocumentKey::new("history-doc").expect("doc"),
        version_id: HistoryVersionId::new("00000000000000000001-00000000000000000000000000000000")
            .expect("version"),
        sequence: 1,
        captured_at_ms: 123,
        bytes_len,
        state: HistoryVersionState::Ordinary,
        old_fingerprint: Fingerprint("old".to_owned()),
        candidate_fingerprint: Fingerprint("new".to_owned()),
        provenance,
    }
}

pub(super) fn read_for(summary: &HistoryVersionSummary, bytes: &[u8]) -> HistoryReadOutcome {
    HistoryReadOutcome::Read {
        summary: summary.clone(),
        bytes: bytes.to_vec(),
        content_fingerprint: nekooffice_platform::history_content_fingerprint(bytes),
    }
}

pub(super) fn start_history_app(
    path: &std::path::Path,
    history: Arc<FakeHistory>,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(Arc::new(LinuxSelectedFilePort::new()))
        .with_selected_file_read_port(Arc::new(LinuxSelectedFileReadPort::new()))
        .with_existing_file_port(Arc::new(LinuxExistingFilePort::new()))
        .with_existing_file_replace_port(Arc::new(LinuxExistingFileReplacePort::new()))
        .with_history_access(history)
        .with_system_locale_port(Arc::new(crate::FixedEnglishLocale));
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
    app.wait_for("id:page-home")?;
    app.on_pick_paths(vec![PathBuf::from(path)])?;
    app.press("id:note-home-open-disk-file")?;
    app.wait_for("id:note-editor")?;
    Ok(app)
}

pub(super) fn fixture_file(name: &str, bytes: &[u8]) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let raw_base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/desktop/src-tauri/target")
        .join("nko-history-ui-tests");
    std::fs::create_dir_all(&raw_base).expect("base");
    let base = std::fs::canonicalize(raw_base).expect("canonical base");
    let dir = base.join(format!(
        "{}-{}-{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("original.md");
    std::fs::write(&path, bytes).expect("write");
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    (dir, path)
}
