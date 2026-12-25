//! Shared app_root helpers for save-history localization tests.

use super::*;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId};
use nekooffice_platform::save_history::{
    HistoryProvenance, HistoryReadOutcome, HistoryVersionState, HistoryVersionSummary,
};
use nekooffice_platform::system_locale::SystemLocalePort;
use nekooffice_platform::{
    LinuxExistingFilePort, LinuxExistingFileReplacePort, LinuxSelectedFilePort,
    LinuxSelectedFileReadPort,
};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};

use crate::history_fixture::{FakeHistory, HistoryGate};
use crate::save_history::{fixture_file, read_for, summary_for};
use crate::save_localization::{acc_name, mutable, mutable_port, switch_to};

pub(super) fn locale_handle() -> (Arc<Mutex<String>>, Arc<AtomicUsize>) {
    mutable()
}

pub(super) fn locale_port(
    tag: &Arc<Mutex<String>>,
    calls: &Arc<AtomicUsize>,
) -> Arc<dyn SystemLocalePort> {
    mutable_port(tag, calls)
}

pub(super) fn switch_locale(
    tag: &Arc<Mutex<String>>,
    app: &mut Headless,
    locale: &str,
) -> Result<(), String> {
    switch_to(tag, app, locale)
}

pub(super) fn localized(locale: &str, id: MessageId) -> String {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).unwrap())
        .expect("resolve")
        .render(&Message::new(id))
        .expect("render")
}

pub(super) fn localized_texts(
    locale: &str,
    id: MessageId,
    args: &[(&'static str, &'static str)],
) -> String {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).unwrap())
        .expect("resolve")
        .render(&Message::with_texts(id, args))
        .expect("render")
}

pub(super) fn start_history_locale_app(
    path: &std::path::Path,
    history: Arc<FakeHistory>,
    locale: Arc<dyn SystemLocalePort>,
    width: f32,
    seed: Option<u64>,
) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let mut props = AppProps::new(StartupPlan::empty(), probe)
        .with_selected_file_port(Arc::new(LinuxSelectedFilePort::new()))
        .with_selected_file_read_port(Arc::new(LinuxSelectedFileReadPort::new()))
        .with_existing_file_port(Arc::new(LinuxExistingFilePort::new()))
        .with_existing_file_replace_port(Arc::new(LinuxExistingFileReplacePort::new()))
        .with_history_access(history)
        .with_system_locale_port(locale);
    if let Some(seed) = seed {
        props = props.with_note_open_ticket_seed(seed);
    }
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(640.0)),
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
    app.wait_for("id:note-tab-1")?;
    Ok(app)
}

pub(super) fn start_mutable_history(
    path: &std::path::Path,
    history: Arc<FakeHistory>,
    tag: &Arc<Mutex<String>>,
    calls: &Arc<AtomicUsize>,
    width: f32,
    seed: Option<u64>,
) -> Result<Headless, String> {
    start_history_locale_app(path, history, locale_port(tag, calls), width, seed)
}

pub(super) fn fixture(name: &str, bytes: &[u8]) -> (PathBuf, PathBuf) {
    fixture_file(name, bytes)
}

pub(super) fn history_summary(
    bytes: u64,
    provenance: HistoryProvenance,
    state: HistoryVersionState,
) -> HistoryVersionSummary {
    let mut summary = summary_for(bytes, provenance);
    summary.state = state;
    summary
}

pub(super) fn history_read(summary: &HistoryVersionSummary, bytes: &[u8]) -> HistoryReadOutcome {
    read_for(summary, bytes)
}

pub(super) fn open_history(app: &mut Headless) -> Result<(), String> {
    app.press("id:note-save-history")?;
    app.wait_for("id:note-save-history-panel")?;
    Ok(())
}

pub(super) fn gate() -> Arc<HistoryGate> {
    HistoryGate::new()
}

pub(super) fn acc(app: &Headless, selector: &str) -> Result<String, String> {
    acc_name(app, selector)
}

#[path = "save_history_localization/guards.rs"]
mod guards;
#[path = "save_history_localization/layout.rs"]
mod layout;
#[path = "save_history_localization/live.rs"]
mod live;
