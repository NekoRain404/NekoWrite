use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_fonts::{
    CancelFlag, Catalog, CatalogFailure, CatalogOutcome, Coverage, FamilyVerification,
    FontCatalogPort, FontFamily, FontFamilyName, FontVariant, Monospace, SystemCatalogRequest,
};
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError};
use nekooffice_platform::LinuxVerifiedRootPort;
use nekooffice_platform::settings::SettingsDocument;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use crate::fake;
use crate::fake::{FakeSettingsPort, Gate, ReadReply, ReadStep, WriteReply, WriteStep};
use crate::support::*;

pub(crate) fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("selector")
        .map(|node| node.name)
        .unwrap_or_default()
}
pub(crate) fn wait_contains(
    app: &mut Headless,
    selector: &str,
    needle: &str,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let value = view_text(app, selector);
        if value.contains(needle) {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!("{selector} did not contain {needle:?}: {value:?}"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

struct AbsentProbe;
impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

pub(crate) fn family(name: &str, weight: u16, mono: bool) -> FontFamily {
    FontFamily {
        name: FontFamilyName::parse(name).unwrap(),
        variants: vec![FontVariant {
            weight,
            italic: false,
            oblique: false,
            stretch: 5,
            variable: false,
        }],
        monospace: if mono {
            Monospace::Monospaced
        } else {
            Monospace::Proportional
        },
        coverage: Coverage::Unverified,
    }
}
pub(crate) fn catalog(families: &[(&str, u16, bool)]) -> Catalog {
    Catalog::from_system(
        families
            .iter()
            .map(|(name, weight, mono)| family(name, *weight, *mono)),
    )
}
pub(crate) fn title(name: &str) -> String {
    format!("{name} · 400 · Proportional · Unverified")
}

pub(crate) struct ScanAction {
    gate: Option<Gate>,
    outcome: CatalogOutcome,
    panic: bool,
}
pub(crate) struct VerifyAction {
    gate: Option<Gate>,
    outcome: FamilyVerification,
    panic: bool,
}
#[derive(Clone)]
pub(crate) struct ScriptedFontPort {
    scans: Arc<Mutex<VecDeque<ScanAction>>>,
    verifies: Arc<Mutex<VecDeque<VerifyAction>>>,
    scan_calls: Arc<AtomicUsize>,
    verify_calls: Arc<AtomicUsize>,
    pub(crate) cancelled_seen: Arc<AtomicUsize>,
    pub(crate) honor_cancel: bool,
}
impl ScriptedFontPort {
    pub(crate) fn new(
        scans: Vec<(Option<Gate>, CatalogOutcome)>,
        verifies: Vec<(Option<Gate>, FamilyVerification)>,
    ) -> Self {
        Self {
            scans: Arc::new(Mutex::new(
                scans
                    .into_iter()
                    .map(|(gate, outcome)| ScanAction {
                        gate,
                        outcome,
                        panic: false,
                    })
                    .collect(),
            )),
            verifies: Arc::new(Mutex::new(
                verifies
                    .into_iter()
                    .map(|(gate, outcome)| VerifyAction {
                        gate,
                        outcome,
                        panic: false,
                    })
                    .collect(),
            )),
            scan_calls: Arc::new(AtomicUsize::new(0)),
            verify_calls: Arc::new(AtomicUsize::new(0)),
            cancelled_seen: Arc::new(AtomicUsize::new(0)),
            honor_cancel: true,
        }
    }
    pub(crate) fn scans(&self) -> usize {
        self.scan_calls.load(Ordering::SeqCst)
    }
    pub(crate) fn panic_scan_at(&self, index: usize) {
        self.scans.lock().unwrap()[index].panic = true;
    }
    pub(crate) fn panic_verify_at(&self, index: usize) {
        self.verifies.lock().unwrap()[index].panic = true;
    }
    pub(crate) fn verifies(&self) -> usize {
        self.verify_calls.load(Ordering::SeqCst)
    }
}
impl FontCatalogPort for ScriptedFontPort {
    fn scan(&self, _request: &SystemCatalogRequest, cancel: &CancelFlag) -> CatalogOutcome {
        self.scan_calls.fetch_add(1, Ordering::SeqCst);
        let action = self.scans.lock().unwrap().pop_front();
        if let Some(gate) = action.as_ref().and_then(|a| a.gate.clone()) {
            gate.enter_and_wait();
        }
        if action.as_ref().is_some_and(|action| action.panic) {
            panic!("scripted scan worker panic");
        }
        if cancel.is_cancelled() {
            self.cancelled_seen.fetch_add(1, Ordering::SeqCst);
            if self.honor_cancel {
                return CatalogOutcome::Cancelled;
            }
        }
        action
            .map(|a| a.outcome)
            .unwrap_or(CatalogOutcome::Failed(CatalogFailure::Io))
    }
    fn verify_family(
        &self,
        _source: nekooffice_fonts::FontSource,
        _family: &FontFamilyName,
        cancel: &CancelFlag,
    ) -> FamilyVerification {
        self.verify_calls.fetch_add(1, Ordering::SeqCst);
        let action = self.verifies.lock().unwrap().pop_front();
        if let Some(gate) = action.as_ref().and_then(|a| a.gate.clone()) {
            gate.enter_and_wait();
        }
        if action.as_ref().is_some_and(|action| action.panic) {
            panic!("scripted verify worker panic");
        }
        if cancel.is_cancelled() {
            self.cancelled_seen.fetch_add(1, Ordering::SeqCst);
            if self.honor_cancel {
                return FamilyVerification::Cancelled;
            }
        }
        action
            .map(|a| a.outcome)
            .unwrap_or(FamilyVerification::Verified)
    }
}

pub(crate) fn start_headless(props: AppProps) -> Result<Headless, String> {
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

pub(crate) fn start_font_app(
    tag: &str,
    port: ScriptedFontPort,
    document: Option<Vec<u8>>,
    writes: Vec<WriteStep>,
) -> Result<(Headless, FakeSettingsPort, fake::FakeLease), String> {
    let base = fresh_base(tag);
    prepare_existing_root(&base);
    let seed = next_generation_seed();
    let read = match document {
        Some(bytes) => ReadReply::Present {
            bytes,
            baseline: fake::baseline(1),
        },
        None => ReadReply::Absent,
    };
    let fake = FakeSettingsPort::new(vec![ReadStep::immediate(read)], writes);
    let lease = fake.install(seed + 1);
    let props = AppProps::new(plan_for_base(&base_string(&base)), Arc::new(FsProbe))
        .with_verified_root_port(Arc::new(LinuxVerifiedRootPort::new()))
        .with_verified_root_seeds(0, seed)
        .with_font_catalog(Arc::new(port));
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
    let mut app = Headless::start(config).map_err(|e| e.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    authorize_existing_root(&mut app)?;
    open_settings(&mut app)?;
    Ok((app, fake, lease))
}

pub(crate) trait FontDocumentExt {
    fn font_field(
        self,
        field: nekooffice_fonts::FontField,
        value: nekooffice_fonts::FontFieldValue,
    ) -> Self;
}
impl FontDocumentExt for SettingsDocument {
    fn font_field(
        self,
        field: nekooffice_fonts::FontField,
        value: nekooffice_fonts::FontFieldValue,
    ) -> Self {
        self.with_font_field(field, value)
            .expect("valid font update")
    }
}

pub(crate) fn save_step(reply: WriteReply) -> WriteStep {
    WriteStep::immediate(reply)
}

pub(crate) fn write_ok(seed: u64, replaced: bool) -> WriteStep {
    if replaced {
        save_step(WriteReply::Replaced(fake::baseline(seed)))
    } else {
        save_step(WriteReply::Created(fake::baseline(seed)))
    }
}

pub(crate) fn reveal(app: &mut Headless, selector: &str) -> Result<(), String> {
    for _ in 0..40 {
        if let Some(layout) = app.screen().layout(selector)?
            && !layout.hidden
            && !layout.clipped
        {
            return Ok(());
        }
        app.scroll("id:settings-scroll", Points(60.0))?;
    }
    Err(format!("{selector} never became visible"))
}

pub(crate) fn choose_family(
    app: &mut Headless,
    control_id: &str,
    name: &str,
) -> Result<(), String> {
    reveal(app, control_id)?;
    app.press(control_id)?;
    let option = format!("role:option[{}]", title(name));
    app.wait_for(&option)?;
    app.press(&option)?;
    app.wait_for_gone("role:listbox", Duration::from_secs(2))?;
    Ok(())
}
