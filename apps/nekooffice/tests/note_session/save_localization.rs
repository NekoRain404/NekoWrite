//! Shared app_root helpers for Note Save / close-feedback localization tests.

use super::*;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};

use nekooffice_app::AppProps;
use nekooffice_platform::SelectedFilePort;
use nekooffice_platform::system_locale::SystemLocalePort;
use nsh_core::PasteEvent;

use crate::save_copy::{FakePort, Gate, PortStep, ReleaseOnDrop, VALID_PATH};

#[path = "save_localization/guards.rs"]
mod guards;
#[path = "save_localization/layout.rs"]
mod layout;
#[path = "save_localization/live.rs"]
mod live;

pub(super) use super::save_new::{wait_save_error, wait_save_status};

pub(super) fn mutable() -> (Arc<Mutex<String>>, Arc<AtomicUsize>) {
    (
        Arc::new(Mutex::new("en".to_owned())),
        Arc::new(AtomicUsize::new(0)),
    )
}

pub(super) fn mutable_port(
    tag: &Arc<Mutex<String>>,
    calls: &Arc<AtomicUsize>,
) -> Arc<dyn SystemLocalePort> {
    Arc::new(MutableLocale {
        tag: Arc::clone(tag),
        calls: Arc::clone(calls),
    })
}

pub(super) fn switch_to(
    tag: &Arc<Mutex<String>>,
    app: &mut Headless,
    locale: &str,
) -> Result<(), String> {
    *tag.lock().expect("locale tag") = locale.to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    Ok(())
}

pub(super) fn acc_name(app: &Headless, selector: &str) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some(selector))?
        .ok_or_else(|| format!("missing {selector}"))?
        .name)
}

pub(super) fn start_locale_app(
    locale: Arc<dyn SystemLocalePort>,
    steps: Vec<PortStep>,
    ticket_seed: Option<u64>,
) -> Result<(Headless, FakePort), String> {
    let fake = FakePort::new(steps);
    let selected: Arc<dyn SelectedFilePort> = Arc::new(fake.clone());
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let mut props = AppProps::new(StartupPlan::empty(), probe).with_selected_file_port(selected);
    if let Some(seed) = ticket_seed {
        props = props.with_note_open_ticket_seed(seed);
    }
    let app = start_with_props_locale(props, locale)?;
    Ok((app, fake))
}

pub(super) fn start_mutable(
    tag: &Arc<Mutex<String>>,
    calls: &Arc<AtomicUsize>,
    steps: Vec<PortStep>,
) -> Result<(Headless, FakePort), String> {
    start_locale_app(mutable_port(tag, calls), steps, None)
}

pub(super) fn save_to(app: &mut Headless, path: &str) -> Result<(), String> {
    app.on_pick_save_path(Some(PathBuf::from(path)))?;
    Ok(())
}

pub(super) fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

pub(super) fn open_dirty_prompt(app: &mut Headless, body: &str) -> Result<(), String> {
    new_note(app, false)?;
    paste(app, body)?;
    app.press("id:note-tab-close-1")?;
    app.wait_for("id:note-close-prompt")?;
    Ok(())
}

pub(super) fn layout_inside(app: &Headless, selector: &str, width: f32) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("{selector} has no layout"))?;
    assert!(
        !layout.hidden && !layout.clipped,
        "{selector} hidden/clipped at {width}: {layout:?}"
    );
    let b = layout.bounds;
    assert!(
        b.size.width.0 > 0.0 && b.size.height.0 > 0.0,
        "{selector} zero size: {b:?}"
    );
    assert!(
        b.origin.x.0 >= -0.5
            && b.origin.y.0 >= -0.5
            && b.origin.x.0 + b.size.width.0 <= width + 0.5
            && b.origin.y.0 + b.size.height.0 <= 640.5,
        "{selector} outside {width}x640: {b:?}"
    );
    Ok(())
}
