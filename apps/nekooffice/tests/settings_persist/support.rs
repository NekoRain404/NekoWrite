use super::*;
pub(super) const ROOT_UNAVAILABLE_TEXT: &str =
    "Authorize a data folder to change and save appearance settings. Settings are disabled.";
pub(super) const LOADING_TEXT: &str = "Loading saved settings…";
pub(super) const DEFAULT_TEXT: &str =
    "Using the default appearance settings. Changes will create settings.json.";
pub(super) const LOADED_TEXT: &str = "Appearance settings loaded from the data folder.";
pub(super) const SAVING_TEXT: &str = "Saving appearance settings…";
pub(super) const SAVED_TEXT: &str = "Appearance settings saved to the data folder.";
pub(super) const FAILED_TEXT: &str = "Appearance applied for this session, but it was not saved; this write did not change settings.json.";
pub(super) const UNCERTAIN_TEXT: &str = "The save result is uncertain; appearance settings apply for this session only. The saved file was not changed again.";
pub(super) const CORRUPT_TEXT: &str = "settings.json is invalid; it was left unchanged. Using the built-in appearance and system motion rules in this session; settings are read-only.";
pub(super) const UNSUPPORTED_TEXT: &str = "settings.json uses an unsupported schema; it was left unchanged. Using the built-in appearance and system motion rules in this session; settings are read-only.";
pub(super) const UNREADABLE_TEXT: &str = "settings.json could not be read safely; it was left unchanged. Using the built-in appearance and system motion rules in this session; settings are read-only.";
pub(super) const ROOT_UNSAFE_TEXT: &str = "The data folder permissions are not safe for settings; settings are disabled and the built-in appearance with system motion rules is used.";
pub(super) const ROOT_INVALID_TEXT: &str = "The data folder authorization is no longer current; the built-in appearance with system motion rules was restored for this session and settings are read-only.";

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::fake::ReadReply;
use nekooffice_migration::fresh_root::{CancelFlag, FreshRootRequest, RootRecord};
use nekooffice_migration::{StartupEnvironment, plan_from_environment};
use nekooffice_platform::settings::{ColorSchemeChoice, SettingsCancelFlag, SettingsDocument};
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nekooffice_platform::{
    LinuxVerifiedRootPort, RootCurrentState, VerificationGeneration, VerifiedRoot,
    VerifiedRootOutcome, VerifiedRootPort,
};

pub(super) struct FixedEnglishLocale;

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

pub(super) struct FsProbe;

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

pub(super) fn next_generation_seed() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1_000_000);
    NEXT.fetch_add(1_000, Ordering::SeqCst)
}

pub(super) fn fresh_base(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nko-settings-persist");
    std::fs::create_dir_all(&base).expect("fixture base");
    let base = std::fs::canonicalize(&base).expect("canonical base");
    let dir = base.join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("case dir");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).expect("case mode");
    dir
}

pub(super) fn base_string(base: &Path) -> String {
    base.to_str().expect("utf8 base").to_owned()
}

pub(super) fn plan_for_base(base: &str) -> StartupPlan {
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

pub(super) fn prepare_existing_root(base: &Path) {
    let outcome = LinuxVerifiedRootPort::new().create_fresh(
        &request_for(base),
        nekooffice_platform::VerificationGeneration::new(1).expect("generation"),
        &CancelFlag::new(),
    );
    assert!(matches!(outcome, VerifiedRootOutcome::Authorized(_)));
}

pub(super) fn create_verified_root(base: &Path, generation: u64) -> VerifiedRoot {
    let outcome = LinuxVerifiedRootPort::new().create_fresh(
        &request_for(base),
        VerificationGeneration::new(generation).expect("generation"),
        &CancelFlag::new(),
    );
    match outcome {
        VerifiedRootOutcome::Authorized(root) => root,
        other => panic!("unexpected verified root outcome: {other:?}"),
    }
}

pub(super) fn start_root_app(base: &Path, generation_seed: u64) -> Result<Headless, String> {
    start_root_app_with_port(
        base,
        generation_seed,
        Arc::new(LinuxVerifiedRootPort::new()),
    )
}

pub(super) fn start_root_app_with_port(
    base: &Path,
    generation_seed: u64,
    port: Arc<dyn VerifiedRootPort>,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(FsProbe);
    let props = AppProps::new(plan_for_base(&base_string(base)), probe)
        .with_verified_root_port(port)
        .with_verified_root_seeds(0, generation_seed)
        .with_system_locale_port(Arc::new(FixedEnglishLocale));
    start_headless(props)
}

pub(super) struct GatedRootPort {
    inner: LinuxVerifiedRootPort,
    gate: crate::fake::Gate,
}

impl GatedRootPort {
    pub(super) fn new(gate: crate::fake::Gate) -> Self {
        Self {
            inner: LinuxVerifiedRootPort::new(),
            gate,
        }
    }
}

impl VerifiedRootPort for GatedRootPort {
    fn create_fresh(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        self.inner.create_fresh(request, generation, cancel)
    }

    fn verify_existing(
        &self,
        request: &FreshRootRequest,
        generation: VerificationGeneration,
        cancel: &CancelFlag,
    ) -> VerifiedRootOutcome {
        self.inner.verify_existing(request, generation, cancel)
    }

    fn check_current(&self, root: &VerifiedRoot) -> RootCurrentState {
        self.gate.enter_and_wait();
        self.inner.check_current(root)
    }
}

pub(super) fn wait_until(
    app: &mut Headless,
    mut condition: impl FnMut(&Headless) -> bool,
    what: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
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

pub(super) fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected:?}"),
    )
}

pub(super) fn wait_status(app: &mut Headless, kind: &str, copy: &str) -> Result<(), String> {
    wait_text(app, "id:settings-status-kind", kind)?;
    wait_text(app, "id:settings-save-status", copy)?;
    Ok(())
}

pub(super) fn authorize_existing_root(app: &mut Headless) -> Result<(), String> {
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
    app.wait_for_gone("id:verified-root-result-panel", Duration::from_secs(2))?;
    app.wait_for("id:page-home")?;
    Ok(())
}

pub(super) fn open_settings(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:settings-open")?;
    app.press("id:settings-open")?;
    app.wait_for("id:settings-panel")?;
    Ok(())
}

pub(super) fn assert_visible_layout(app: &Headless, selector: &str) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} must be visible without clipping: {layout:?}"
    );
    assert!(
        layout.bounds.size.width.0 > 0.0 && layout.bounds.size.height.0 > 0.0,
        "{selector} must have nonzero bounds: {layout:?}"
    );
    let bounds = layout.bounds;
    assert!(
        bounds.origin.x.0 >= 0.0
            && bounds.origin.y.0 >= 0.0
            && bounds.origin.x.0 + bounds.size.width.0 <= 960.0
            && bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
        "{selector} must stay inside 960x640: {bounds:?}"
    );
    Ok(())
}

pub(super) fn root_file(base: &Path) -> PathBuf {
    base.join("nekooffice")
}

pub(super) fn settings_path(base: &Path) -> PathBuf {
    root_file(base).join("settings.json")
}

pub(super) fn assert_settings_file(base: &Path, bytes: &[u8]) -> Result<(), String> {
    let path = settings_path(base);
    assert_eq!(std::fs::read(&path).expect("settings bytes"), bytes);
    let meta = std::fs::metadata(&path).expect("settings metadata");
    assert_eq!(meta.mode() & 0o7777, 0o600);
    assert_eq!(meta.nlink(), 1);
    assert_eq!(meta.uid(), nix_uid());
    Ok(())
}

fn nix_uid() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").expect("proc self").uid()
}

pub(super) fn background_color(app: &Headless) -> Option<u32> {
    app.screen()
        .view_style("id:bootstrap-root")
        .ok()
        .flatten()
        .and_then(|style| style.background_color)
}

pub(super) fn near_limit_dark_doc() -> Vec<u8> {
    let prefix = br#"{"schema":1,"colorScheme":"dark","x":""#;
    let suffix = br#""}"#;
    let minimal = SettingsDocument::decode(&[prefix.as_slice(), suffix.as_slice()].concat())
        .expect("minimal");
    let light_len = minimal
        .with_color_scheme(ColorSchemeChoice::Light)
        .encode()
        .expect("light minimal")
        .len();
    let need = 65_536 - light_len;
    let mut input = prefix.to_vec();
    input.extend(std::iter::repeat_n(b'a', need));
    input.extend_from_slice(suffix);
    let doc = SettingsDocument::decode(&input).expect("near limit");
    assert_eq!(
        doc.with_color_scheme(ColorSchemeChoice::Light)
            .encode()
            .expect("light fits")
            .len(),
        65_536
    );
    assert!(
        doc.with_color_scheme(ColorSchemeChoice::System)
            .encode()
            .is_err()
    );
    input
}

pub(super) fn initial_system() -> ReadStep {
    ReadStep::immediate(ReadReply::Present {
        bytes: fake::document_bytes(ColorSchemeChoice::System),
        baseline: fake::baseline(1),
    })
}
