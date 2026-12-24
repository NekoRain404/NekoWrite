//! NKO-101/103 in-memory Markdown source notes: pure session transitions plus
//! headless `app_root` behavior over the real Main window path.

#![cfg(target_os = "linux")]

use std::sync::Arc;
use std::time::{Duration, Instant};

use nekooffice_app::AppProps;
use nekooffice_app::startup_migration::app_root;
use nekooffice_migration::{CandidateRoot, RootPresence, RootProbe, RootProbeError, StartupPlan};
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

#[path = "note_session/basic.rs"]
mod basic;
#[path = "note_session/close.rs"]
mod close;
#[path = "note_session/close_prompt_copy.rs"]
mod close_prompt_copy;
#[path = "note_session/command_palette.rs"]
mod command_palette;
#[path = "note_session/history_fixture.rs"]
mod history_fixture;
#[path = "note_session/new_shortcut.rs"]
mod new_shortcut;
#[path = "note_session/open.rs"]
mod open;
#[path = "note_session/open_disk.rs"]
mod open_disk;
#[path = "note_session/pure.rs"]
mod pure;
#[path = "note_session/regression.rs"]
mod regression;
#[path = "note_session/rename.rs"]
mod rename;
#[path = "note_session/save_copy.rs"]
mod save_copy;
#[path = "note_session/save_existing.rs"]
mod save_existing;
#[path = "note_session/save_history.rs"]
mod save_history;
#[path = "note_session/save_new.rs"]
mod save_new;
#[path = "note_session/search.rs"]
mod search;
#[path = "note_session/tab_close_shortcut.rs"]
mod tab_close_shortcut;
#[path = "note_session/tab_cycle.rs"]
mod tab_cycle;
#[path = "note_session/trash.rs"]
mod trash;
#[path = "note_session/undo_redo.rs"]
mod undo_redo;
#[path = "note_session/window.rs"]
mod window;

struct AbsentProbe;

impl RootProbe for AbsentProbe {
    fn probe(&self, _root: &CandidateRoot) -> Result<RootPresence, RootProbeError> {
        Ok(RootPresence::Absent)
    }
}

fn start_with_props(props: AppProps) -> Result<Headless, String> {
    let props = props.with_default_history_access(crate::history_fixture::fake_history());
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

fn start_headless() -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    start_with_props(AppProps::new(StartupPlan::empty(), probe))
}

fn start_with_note_seed(documents: u64, displays: u64) -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props =
        AppProps::new(StartupPlan::empty(), probe).with_note_sequence_seed(documents, displays);
    start_with_props(props)
}

fn start_with_edit_refusal() -> Result<Headless, String> {
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::new(StartupPlan::empty(), probe).with_note_edit_refusal_probe();
    start_with_props(props)
}

fn view_text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}

fn editor_text(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-editor")
        .expect("one editor input")
        .unwrap_or("")
        .to_owned()
}

fn memory_source(app: &Headless) -> String {
    view_text(app, "id:note-memory-source")
}

fn has_text(app: &Headless, text: &str) -> bool {
    app.screen().texts().contains(&text)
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
                "timed out waiting for {what}; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(
        app,
        |app| view_text(app, selector) == expected,
        &format!("{selector} == {expected:?}"),
    )
}

fn new_note(app: &mut Headless, mdx: bool) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    if mdx {
        app.press("id:note-home-new-mdx")?;
    } else {
        app.press("id:note-home-new-md")?;
    }
    app.wait_for("id:note-editor")?;
    Ok(())
}
