//! Six-language slice for FreshRoot creation and observation fixed copy.
//! Confirmation rows share the localized row renderer.

use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId, ResolvedCatalog};
use nekooffice_migration::fresh_root::{
    CancelFlag, FreshRootCreateOutcome, FreshRootDirectoryObservation, FreshRootEntries,
    FreshRootEntry, FreshRootGuardState, FreshRootObservation, FreshRootObserveOutcome,
    FreshRootPort, FreshRootRecordFile, FreshRootRecordObservation, FreshRootRefusal,
    FreshRootRequest, ROOT_RECORD_LEAF,
};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
const NEW_ID: &str = "nekooffice";
const LONG_PANIC: &str = "scripted fresh-root worker failure with a deliberately long diagnostic message that must wrap inside the scroll region without pushing controls outside the window or widening the panel past the viewport";
const CREATE_BUTTONS: [&str; 5] = [
    "id:create-root-confirm",
    "id:create-root-confirm-cancel",
    "id:data-location-retry",
    "id:data-location-close",
    "id:data-location-cancel",
];
const RUNNING_BUTTONS: [&str; 4] = [
    "id:create-root-running-cancel",
    "id:create-root-running-close",
    "id:data-location-retry",
    "id:data-location-cancel",
];

struct FixedLocale(&'static str);

impl SystemLocalePort for FixedLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![LanguageTag::parse(self.0).expect("tag")])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct MutableLocale {
    tag: Arc<Mutex<String>>,
    calls: Arc<AtomicUsize>,
}

impl SystemLocalePort for MutableLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let tag = self.tag.lock().expect("tag").clone();
        SystemLocaleRead::Candidates(vec![LanguageTag::parse(&tag).expect("tag")])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

fn resolved(locale: &str) -> ResolvedCatalog {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).expect("tag"))
        .expect("resolve")
}

fn copy(res: &ResolvedCatalog, id: MessageId) -> String {
    res.render(&Message::new(id)).expect("message")
}

fn start_locale(
    props: AppProps,
    locale_port: Arc<dyn SystemLocalePort>,
    fresh_port: Arc<dyn FreshRootPort>,
    width: f32,
) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(
            props
                .with_system_locale_port(locale_port)
                .with_fresh_root_port(fresh_port),
        ))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

fn start_fixed(
    locale: &'static str,
    fresh: Arc<dyn FreshRootPort>,
    width: f32,
) -> Result<Headless, String> {
    let probe = Arc::new(ScriptedProbe::new(all_script()));
    start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale(locale)),
        fresh,
        width,
    )
}

fn start_fixed_with_probe_handle(
    locale: &'static str,
    fresh: Arc<dyn FreshRootPort>,
    width: f32,
) -> Result<(Headless, Arc<ScriptedProbe>), String> {
    let probe = Arc::new(ScriptedProbe::new(all_script()));
    let app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale(locale)),
        fresh,
        width,
    )?;
    Ok((app, probe))
}

fn start_fixed_with_probe(
    locale: &'static str,
    script: Vec<ScriptedCall>,
    fresh: Arc<dyn FreshRootPort>,
    width: f32,
) -> Result<Headless, String> {
    let probe = Arc::new(ScriptedProbe::new(script));
    start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale(locale)),
        fresh,
        width,
    )
}

fn start_fixed_at_generation(
    locale: &'static str,
    script: Vec<ScriptedCall>,
    fresh: Arc<dyn FreshRootPort>,
    width: f32,
    generation: u64,
) -> Result<Headless, String> {
    let probe = Arc::new(ScriptedProbe::new(script));
    start_locale(
        AppProps::with_initial_generation(valid_plan(), probe_arc(&probe), generation),
        Arc::new(FixedLocale(locale)),
        fresh,
        width,
    )
}

fn all_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]
}

fn new_present_script() -> Vec<ScriptedCall> {
    vec![
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]
}

fn valid_observation(request: &FreshRootRequest) -> FreshRootObservation {
    let record = FreshRootRecordFile::new(true, request.record_bytes().to_vec())
        .expect("bounded fixture record");
    FreshRootObservation::new(
        FreshRootEntries::One(FreshRootEntry::new(ROOT_RECORD_LEAF).expect("record leaf")),
        FreshRootRecordObservation::Present(record),
        [FreshRootGuardState::Absent; 2],
        FreshRootDirectoryObservation::new(17, 23, 1000, 0o040700, true, true, true),
        true,
        true,
    )
}

#[derive(Clone, Copy)]
enum CreateReply {
    Success,
    Refused,
    AlreadyPresent,
    MayHaveChanged,
    Indeterminate,
    Panic,
}

enum CreateStep {
    Immediate(CreateReply),
    Blocked {
        gate: Arc<CallGate>,
        reply: CreateReply,
    },
}

struct FakeFreshRootPort {
    script: Mutex<VecDeque<CreateStep>>,
    creates: AtomicUsize,
}

impl FakeFreshRootPort {
    fn new(script: Vec<CreateStep>) -> Arc<Self> {
        Arc::new(Self {
            script: Mutex::new(script.into()),
            creates: AtomicUsize::new(0),
        })
    }

    fn creates(&self) -> usize {
        self.creates.load(Ordering::SeqCst)
    }
}

fn create_outcome(reply: CreateReply, request: &FreshRootRequest) -> FreshRootCreateOutcome {
    match reply {
        CreateReply::Success => {
            FreshRootCreateOutcome::CreatedConfirmed(valid_observation(request))
        }
        CreateReply::Refused => {
            FreshRootCreateOutcome::RefusedNoChange(FreshRootRefusal::Unsupported)
        }
        CreateReply::AlreadyPresent => FreshRootCreateOutcome::AlreadyPresent,
        CreateReply::MayHaveChanged => FreshRootCreateOutcome::MayHaveChanged,
        CreateReply::Indeterminate => FreshRootCreateOutcome::Indeterminate,
        CreateReply::Panic => panic!("{LONG_PANIC}"),
    }
}

impl FreshRootPort for FakeFreshRootPort {
    fn create(&self, request: &FreshRootRequest, _cancel: &CancelFlag) -> FreshRootCreateOutcome {
        self.creates.fetch_add(1, Ordering::SeqCst);
        let step = self
            .script
            .lock()
            .expect("script")
            .pop_front()
            .unwrap_or(CreateStep::Immediate(CreateReply::Indeterminate));
        match step {
            CreateStep::Immediate(reply) => create_outcome(reply, request),
            CreateStep::Blocked { gate, reply } => {
                gate.enter_and_wait();
                create_outcome(reply, request)
            }
        }
    }

    fn observe(&self, _request: &FreshRootRequest) -> FreshRootObserveOutcome {
        FreshRootObserveOutcome::Indeterminate
    }
}

#[derive(Clone, Copy)]
enum ObserveReply {
    Observed,
    Indeterminate,
    Panic,
}

struct GatedObservePort {
    gate: Arc<CallGate>,
    reply: ObserveReply,
    calls: AtomicUsize,
}

impl GatedObservePort {
    fn new(gate: Arc<CallGate>, reply: ObserveReply) -> Arc<Self> {
        Arc::new(Self {
            gate,
            reply,
            calls: AtomicUsize::new(0),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl FreshRootPort for GatedObservePort {
    fn create(&self, _request: &FreshRootRequest, _cancel: &CancelFlag) -> FreshRootCreateOutcome {
        FreshRootCreateOutcome::Indeterminate
    }

    fn observe(&self, request: &FreshRootRequest) -> FreshRootObserveOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.gate.enter_and_wait();
        match self.reply {
            ObserveReply::Observed => FreshRootObserveOutcome::Observed(valid_observation(request)),
            ObserveReply::Indeterminate => FreshRootObserveOutcome::Indeterminate,
            ObserveReply::Panic => panic!("{LONG_PANIC}"),
        }
    }
}

fn arc_port(port: Arc<FakeFreshRootPort>) -> Arc<dyn FreshRootPort> {
    port
}

fn arc_observe(port: Arc<GatedObservePort>) -> Arc<dyn FreshRootPort> {
    port
}

fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, selector) == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} == {expected:?}; got {:?}",
                view_text(app, selector)
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_present_local(app: &mut Headless, selector: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if app.screen().matches(selector)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {selector}"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn status(row: &str) -> String {
    format!("id:data-location-status-{row}")
}

fn open_check(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:check-data-locations")?;
    open_panel(app)?;
    Ok(())
}

fn assert_button(app: &Headless, selector: &str, expected: &str) -> Result<(), String> {
    assert_eq!(view_text(app, selector), expected, "{selector}");
    assert_eq!(
        app.screen()
            .accessibility(Some(selector))?
            .expect("button node")
            .name,
        expected,
        "{selector}"
    );
    Ok(())
}

fn has_plain_text(app: &Headless, expected: &str) -> bool {
    app.screen().texts().contains(&expected)
}

fn wait_id(
    app: &mut Headless,
    selector: &str,
    res: &ResolvedCatalog,
    id: MessageId,
) -> Result<(), String> {
    wait_text(app, selector, &copy(res, id))
}

fn button_id(
    app: &Headless,
    selector: &str,
    res: &ResolvedCatalog,
    id: MessageId,
) -> Result<(), String> {
    assert_button(app, selector, &copy(res, id))
}

fn assert_localized_row_labels(app: &Headless, res: &ResolvedCatalog) -> Result<(), String> {
    for (row, id) in [
        (NEW_ID, MessageId::DataLocationRowNekoOffice),
        ("dev.nekowite.app", MessageId::DataLocationRowLegacy),
        (
            "nekooffice.migration",
            MessageId::DataLocationRowMigrationMarker,
        ),
    ] {
        let row_text = view_text(app, &format!("id:data-location-row-{row}"));
        let expected = copy(res, id);
        assert!(
            row_text.contains(&expected),
            "{row}: {row_text:?} missing {expected:?}"
        );
    }
    Ok(())
}

fn assert_confirmation_paths(app: &Headless) -> Result<(), String> {
    for row in ROW_IDS {
        assert_eq!(
            view_text(app, &format!("id:data-location-path-{row}")),
            format!("/tmp/nko129-app-xdg/{row}"),
            "{row}"
        );
    }
    Ok(())
}

#[path = "locale/confirm.rs"]
mod confirm;
#[path = "locale/layout.rs"]
mod layout;
#[path = "locale/observe.rs"]
mod observe;
#[path = "locale/running.rs"]
mod running;

fn open_create_outcome(
    locale: &'static str,
    reply: CreateReply,
    width: f32,
) -> Result<(Headless, Arc<FakeFreshRootPort>), String> {
    let port = FakeFreshRootPort::new(vec![CreateStep::Immediate(reply)]);
    let mut app = start_fixed_with_probe(locale, all_script(), arc_port(port.clone()), width)?;
    open_check(&mut app)?;
    wait_present_local(&mut app, "id:create-empty-root")?;
    app.press("id:create-empty-root")?;
    wait_present_local(&mut app, "id:create-root-confirm")?;
    app.press("id:create-root-confirm")?;
    wait_present_local(&mut app, "id:create-root-result-kind")?;
    Ok((app, port))
}

fn open_observe_outcome(
    locale: &'static str,
    reply: ObserveReply,
    width: f32,
) -> Result<(Headless, Arc<GatedObservePort>), String> {
    let gate = CallGate::new();
    gate.release();
    let port = GatedObservePort::new(gate, reply);
    let mut app = start_fixed_with_probe(
        locale,
        new_present_script(),
        arc_observe(port.clone()),
        width,
    )?;
    open_check(&mut app)?;
    wait_present_local(&mut app, "id:observe-existing-root")?;
    app.press("id:observe-existing-root")?;
    wait_present_local(&mut app, "id:observe-root-result-kind")?;
    Ok((app, port))
}

fn switch_to(tag: &Arc<Mutex<String>>, app: &mut Headless, locale: &str) -> Result<(), String> {
    *tag.lock().expect("tag") = locale.to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    Ok(())
}

fn start_mutable_with_probe(
    tag: Arc<Mutex<String>>,
    calls: Arc<AtomicUsize>,
    script: Vec<ScriptedCall>,
    fresh: Arc<dyn FreshRootPort>,
) -> Result<(Headless, Arc<ScriptedProbe>), String> {
    let probe = Arc::new(ScriptedProbe::new(script));
    let app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(MutableLocale { tag, calls }),
        fresh,
        960.0,
    )?;
    Ok((app, probe))
}

fn start_mutable(
    tag: Arc<Mutex<String>>,
    calls: Arc<AtomicUsize>,
    script: Vec<ScriptedCall>,
    fresh: Arc<dyn FreshRootPort>,
) -> Result<Headless, String> {
    start_mutable_with_probe(tag, calls, script, fresh).map(|(app, _)| app)
}
