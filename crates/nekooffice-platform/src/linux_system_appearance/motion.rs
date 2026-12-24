//! Read-only GTK animation preference plus an explicit GNOME key source where
//! available. A bare GTK default of `true` is not proof of a system preference,
//! so it reports Unknown (which safely disables motion). A false value or an
//! observed change is explicit enough to report.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nekooffice_appearance::{Observed, SystemMotion};
use nsh_platform_linux::gtk4::{Settings, gio, glib::thread_guard::ThreadGuard, prelude::*};

pub(super) fn read(changed_seen: &AtomicBool) -> Observed<SystemMotion> {
    if !nsh_platform_linux::gtk4::is_initialized() {
        return Observed::Unknown;
    }
    if let Some(settings) = gnome_motion_settings() {
        return Observed::Known(map_boolean(settings.boolean("enable-animations")));
    }
    let Some(settings) = Settings::default() else {
        return Observed::Unknown;
    };
    match settings.property::<bool>("gtk-enable-animations") {
        false => Observed::Known(SystemMotion::Reduce),
        true if changed_seen.load(Ordering::SeqCst) => Observed::Known(SystemMotion::NoPreference),
        true => Observed::Unknown,
    }
}

pub(super) fn watch(changed_seen: Arc<AtomicBool>, changed: Rc<dyn Fn()>) -> Vec<Rc<dyn Fn()>> {
    if !nsh_platform_linux::gtk4::is_initialized() {
        return Vec::new();
    }
    let mut closers: Vec<Rc<dyn Fn()>> = Vec::new();
    if let Some(settings) = gnome_motion_settings() {
        let seen = Arc::clone(&changed_seen);
        let signal = Rc::clone(&changed);
        let id = settings.connect_changed(Some("enable-animations"), move |_, _| {
            seen.store(true, Ordering::SeqCst);
            signal();
        });
        let settings = settings.clone();
        let id = RefCell::new(Some(id));
        closers.push(Rc::new(move || {
            if let Some(id) = id.borrow_mut().take() {
                settings.disconnect(id);
            }
        }));
    }
    if let Some(settings) = Settings::default() {
        let seen = ThreadGuard::new(Arc::clone(&changed_seen));
        let changed = ThreadGuard::new(changed);
        let id = settings.connect_notify(Some("gtk-enable-animations"), move |_, _| {
            seen.get_ref().store(true, Ordering::SeqCst);
            (changed.get_ref())();
        });
        let settings = settings.clone();
        let id = RefCell::new(Some(id));
        closers.push(Rc::new(move || {
            if let Some(id) = id.borrow_mut().take() {
                settings.disconnect(id);
            }
        }));
    }
    closers
}

fn map_boolean(enabled: bool) -> SystemMotion {
    if enabled {
        SystemMotion::NoPreference
    } else {
        SystemMotion::Reduce
    }
}

/// Only a desktop that explicitly owns this key is authoritative. On other
/// sessions GTK's default `true` remains Unknown rather than allowing motion.
fn gnome_motion_settings() -> Option<gio::Settings> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .ok()?
        .to_ascii_uppercase();
    if !desktop.split(':').any(|part| part.contains("GNOME")) {
        return None;
    }
    let source = gio::SettingsSchemaSource::default()?;
    let schema = source.lookup("org.gnome.desktop.interface", true)?;
    if !schema.has_key("enable-animations") {
        return None;
    }
    Some(gio::Settings::new("org.gnome.desktop.interface"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_false_is_explicit_reduce_without_an_observed_change() {
        assert_eq!(map_boolean(false), SystemMotion::Reduce);
        assert_eq!(map_boolean(true), SystemMotion::NoPreference);
    }
}
