//! Headless real-app component host and waiting helpers for Writer tests.

use std::any::Any;
use std::panic::AssertUnwindSafe;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use nekooffice_docs::Page;
use nsh_core::element::Root;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use crate::note::{NoteFilePorts, NoteUi, close_feedback, document_panel, home_section, tab_strip};

use super::fixtures::make_note;

type Setup = Box<dyn FnOnce() -> NoteUi + Send + 'static>;
type Body = Box<dyn FnOnce() -> Result<(), String> + Send + 'static>;
type ProbeAction = Box<dyn FnOnce() + Send + 'static>;

enum ProbeSlot {
    Ui(Setup),
    Logic(Body),
}

static PROBE_SERIAL: Mutex<()> = Mutex::new(());
static PROBE_SLOT: Mutex<Option<ProbeSlot>> = Mutex::new(None);
static PROBE_ACTION: Mutex<Option<ProbeAction>> = Mutex::new(None);

pub(crate) fn set_probe_action(action: impl FnOnce() + Send + 'static) {
    *lock(&PROBE_ACTION) = Some(Box::new(action));
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn panic_text(payload: Box<dyn Any + Send>) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic".to_owned())
}

fn engine_config(root: Root, width: f32, height: f32) -> EngineConfig {
    EngineConfig {
        viewport: Size::new(Points(width), Points(height)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(root)
    }
}

pub(crate) fn writer_shell(note: NoteUi) -> impl IntoElement {
    view()
        .test_id("writer-probe-root")
        .flex_col()
        .w_full()
        .min_h(px(0.0))
        .child(tab_strip(note))
        .child(when(
            move || note.is_page(Page::Home),
            move || home_section(note),
        ))
        .child(when(
            move || note.has_active_document(),
            move || document_panel(note),
        ))
        .child(close_feedback(note))
        .child(
            nsh_base::button()
                .test_id("writer-probe-action")
                .on_press(move || {
                    if let Some(action) = lock(&PROBE_ACTION).take() {
                        action();
                    }
                })
                .child("action"),
        )
}

#[component]
pub(crate) fn WriterProbe() -> impl IntoElement {
    match lock(&PROBE_SLOT).take().expect("writer probe slot") {
        ProbeSlot::Ui(setup) => {
            let note = setup();
            let close_note = note;
            nsh_core::element::desktop::window()
                .id("main")
                .title("Writer probe")
                .attributes({
                    let mut attributes = nsh_core::desktop::WindowAttributes::default();
                    attributes.close_on_press = Some(false);
                    attributes
                })
                .on_close_press(move |_| {
                    close_note.close_requests.update(|count| *count += 1);
                })
                .content(move || {
                    let win = nsh_core::element::desktop::current_window();
                    crate::note::bind_window(note, &win);
                    writer_shell(note)
                })
                .into_element()
        }
        ProbeSlot::Logic(body) => {
            let output = match std::panic::catch_unwind(AssertUnwindSafe(body)) {
                Ok(Ok(())) => "ok".to_owned(),
                Ok(Err(error)) => format!("error: {error}"),
                Err(payload) => format!("panic: {}", panic_text(payload)),
            };
            nsh_core::element::desktop::window()
                .id("writer-logic-probe")
                .title("Writer logic probe")
                .content(move || {
                    nsh_core::prelude::text(output.clone()).test_id("writer-logic-probe")
                })
                .into_element()
        }
    }
}

pub(crate) struct WriterApp {
    app: Headless,
    _serial: MutexGuard<'static, ()>,
}

impl std::ops::Deref for WriterApp {
    type Target = Headless;

    fn deref(&self) -> &Self::Target {
        &self.app
    }
}

impl std::ops::DerefMut for WriterApp {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.app
    }
}

pub(crate) fn start_writer_app<F>(ports: NoteFilePorts, setup: F) -> Result<WriterApp, String>
where
    F: FnOnce(NoteUi) -> NoteUi + Send + 'static,
{
    start_writer_app_sized(ports, 960.0, 640.0, setup)
}

pub(crate) fn start_writer_app_sized<F>(
    ports: NoteFilePorts,
    width: f32,
    height: f32,
    setup: F,
) -> Result<WriterApp, String>
where
    F: FnOnce(NoteUi) -> NoteUi + Send + 'static,
{
    let serial = lock(&PROBE_SERIAL);
    *lock(&PROBE_ACTION) = None;
    *lock(&PROBE_SLOT) = Some(ProbeSlot::Ui(Box::new(move || setup(make_note(ports, 0)))));
    let mut app = match Headless::start(engine_config(Root::of::<WriterProbe>(), width, height)) {
        Ok(app) => app,
        Err(error) => {
            let _ = lock(&PROBE_SLOT).take();
            return Err(error.to_string());
        }
    };
    app.answer_picks_myself();
    wait_present(&mut app, "id:writer-probe-root")?;
    Ok(WriterApp {
        app,
        _serial: serial,
    })
}

pub(crate) fn run_in_engine<F>(body: F) -> Result<(), String>
where
    F: FnOnce() -> Result<(), String> + Send + 'static,
{
    let _serial = lock(&PROBE_SERIAL);
    *lock(&PROBE_ACTION) = None;
    *lock(&PROBE_SLOT) = Some(ProbeSlot::Logic(Box::new(body)));
    let mut app = match Headless::start(engine_config(Root::of::<WriterProbe>(), 960.0, 640.0)) {
        Ok(app) => app,
        Err(error) => {
            let _ = lock(&PROBE_SLOT).take();
            return Err(error.to_string());
        }
    };
    app.wait_for("id:writer-logic-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:writer-logic-probe"))?
        .ok_or_else(|| "missing writer logic probe".to_owned())?
        .name;
    if name == "ok" { Ok(()) } else { Err(name) }
}

pub(crate) fn text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

pub(crate) fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}

pub(crate) fn enabled(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().enabled(selector)
}

fn wait_until(
    app: &mut Headless,
    selector: &str,
    ok: impl Fn(&Headless) -> bool,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if ok(app) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector}, got {:?}",
                text(app, selector)
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

pub(crate) fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    wait_until(app, selector, |app| text(app, selector) == expected)
}

pub(crate) fn wait_present(app: &mut Headless, selector: &str) -> Result<(), String> {
    wait_until(app, selector, |app| {
        app.screen().matches(selector).unwrap_or(false)
    })
}
