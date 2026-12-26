#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nekooffice_app::AppProps;
use nekooffice_app::engine_startup::{EngineCheckOutcome, EngineStartupPlan, EngineStartupTarget};
use nekooffice_app::startup_migration::app_root;
use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, BuildId, CompatibilityQuery, EngineId, ResourcePath, TargetId,
    VersionToken,
};
use nekooffice_localization::MessageId;
use nekooffice_migration::{
    CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupEnvironment,
    plan_from_environment,
};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};
use nekooffice_platform::{LinuxVerifiedRootPort, VerifiedRootPort};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

static NEXT_BASE: AtomicU64 = AtomicU64::new(0);

pub struct TempBase {
    pub path: PathBuf,
}

impl TempBase {
    pub fn new(label: &str) -> Self {
        let id = NEXT_BASE.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "nko-engine-startup-it-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp base");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("base mode");
        Self { path }
    }
}

impl Drop for TempBase {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o700));
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub struct FixedLocale(pub &'static str);

impl SystemLocalePort for FixedLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse(self.0).expect("tag"),
        ])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

pub struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

pub fn office_id() -> EngineId {
    EngineId::parse("office").expect("office id")
}

pub fn tex_id() -> EngineId {
    EngineId::parse("tex").expect("tex id")
}

pub fn targets() -> Vec<EngineStartupTarget> {
    let target_id = TargetId::parse("linux-x86_64").expect("target");
    let make = |engine: EngineId, manifest: &str, abi: &str, label: MessageId| {
        let query = CompatibilityQuery::new(
            engine.clone(),
            target_id.clone(),
            vec![AbiContract::new(
                AbiId::parse(abi).expect("abi"),
                AbiVersion::new(1).expect("abi version"),
            )],
            vec![],
        )
        .expect("query");
        EngineStartupTarget::new(
            engine,
            ResourcePath::parse(manifest).expect("manifest"),
            label,
            query,
        )
        .expect("target")
    };
    vec![
        make(
            office_id(),
            "share/nekooffice/engine.json",
            "office-abi",
            MessageId::EngineStatusOffice,
        ),
        make(
            tex_id(),
            "share/nekooffice/tex/tex.json",
            "tex-abi",
            MessageId::EngineStatusTex,
        ),
    ]
}

pub fn valid_outcome() -> EngineCheckOutcome {
    EngineCheckOutcome::Valid {
        version: VersionToken::parse("7.0.0-fixture").expect("version"),
        build_id: BuildId::parse("fixture-build-7").expect("build"),
    }
}

pub struct ReadyApp {
    pub app: Headless,
    pub base: TempBase,
}

pub fn assert_scroll_reachable(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(!layout.hidden, "{selector} hidden");
    let bounds = layout.bounds;
    assert!(bounds.size.width.0 > 0.0 && bounds.size.height.0 > 0.0);
    assert!(bounds.origin.x.0 >= -0.5);
    assert!(bounds.origin.x.0 + bounds.size.width.0 <= width + 0.5);
    let key = selector.strip_prefix("id:").unwrap_or(selector);
    let nodes = app.screen().layout_nodes();
    let node = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some(key))
        .ok_or_else(|| format!("{selector} missing from layout nodes"))?;
    let mut parent = node.parent;
    while let Some(ancestor) = nodes.iter().find(|node| node.id == parent) {
        if ancestor.clips || ancestor.scroll.is_some() {
            let left = bounds.origin.x.0.max(ancestor.bounds.origin.x.0);
            let top = bounds.origin.y.0.max(ancestor.bounds.origin.y.0);
            let right = (bounds.origin.x.0 + bounds.size.width.0)
                .min(ancestor.bounds.origin.x.0 + ancestor.bounds.size.width.0);
            let bottom = (bounds.origin.y.0 + bounds.size.height.0)
                .min(ancestor.bounds.origin.y.0 + ancestor.bounds.size.height.0);
            assert!(
                right > left && bottom > top,
                "{selector} not reachable inside scroll viewport"
            );
            return Ok(());
        }
        parent = ancestor.parent;
    }
    Ok(())
}

fn wait_until(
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

pub fn wait_present(app: &mut Headless, selector: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| app.screen().matches(selector).unwrap_or(false),
        &format!("{selector} present"),
    )
}

pub fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected}"),
    )
}

pub fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

pub fn start_headless(props: AppProps) -> Result<Headless, String> {
    start_headless_with_locale(props, "en")
}

pub fn start_headless_with_locale(
    props: AppProps,
    locale: &'static str,
) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(
            props.with_system_locale_port(Arc::new(FixedLocale(locale))),
        ))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

pub fn start_ready_app(plan: Arc<EngineStartupPlan>) -> Result<ReadyApp, String> {
    start_ready_app_with_port(plan, Arc::new(LinuxVerifiedRootPort::new()))
}

pub fn start_ready_app_with_port(
    plan: Arc<EngineStartupPlan>,
    port: Arc<dyn VerifiedRootPort>,
) -> Result<ReadyApp, String> {
    let base = TempBase::new("app");
    let startup_plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(base.path.clone().into_os_string()),
        home: None,
    });
    let props = AppProps::new(startup_plan, Arc::new(AbsentProbe))
        .with_verified_root_port(port)
        .with_engine_startup(plan);
    let mut app = start_headless(props)?;
    app.wait_for("id:check-data-locations")?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    wait_present(&mut app, "id:create-verified-root")?;
    app.press("id:create-verified-root")?;
    wait_present(&mut app, "id:verified-root-confirm-panel")?;
    app.press("id:verified-root-confirm")?;
    wait_present(&mut app, "id:verified-root-ready-panel")?;
    app.press("id:verified-root-close")?;
    wait_present(&mut app, "id:engine-status-home")?;
    Ok(ReadyApp { app, base })
}
