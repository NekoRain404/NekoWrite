//! XDG portal color-scheme reader. Uses asynchronous `ReadOne` with a frozen
//! three-second timeout and a main-context cancellation callback. The GTK
//! preference is never used here because applying `set_color_scheme` changes
//! it and would feed the application's own choice back as a system event.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nekooffice_appearance::{Observed, SystemColor};
use nsh_platform_linux::gtk4::gio::{self, prelude::*};
use nsh_platform_linux::gtk4::glib::{self, variant::ToVariant};

use crate::system_appearance::{AppearanceCancel, AppearanceReadRequest, SystemAppearanceRead};

const PORTAL_BUS: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE_NS: &str = "org.freedesktop.appearance";
const COLOR_KEY: &str = "color-scheme";
pub(super) const READ_TIMEOUT: Duration = Duration::from_secs(3);

struct PortalReadState {
    finished: bool,
    cancellable: gio::Cancellable,
    timer: Option<glib::SourceId>,
}

pub(super) fn read_color(
    request: AppearanceReadRequest,
    cancel: AppearanceCancel,
    motion: Observed<nekooffice_appearance::SystemMotion>,
    address: Option<String>,
    done: Rc<dyn Fn(SystemAppearanceRead)>,
) {
    let state = Arc::new(Mutex::new(PortalReadState {
        finished: false,
        cancellable: gio::Cancellable::new(),
        timer: None,
    }));
    let finish = {
        let state = Arc::clone(&state);
        let done = Rc::clone(&done);
        Rc::new(move |color: Observed<SystemColor>| {
            let finish_now = {
                let mut state = state.lock().expect("portal read state");
                if state.finished {
                    false
                } else {
                    state.finished = true;
                    if let Some(timer) = state.timer.take() {
                        timer.remove();
                    }
                    true
                }
            };
            if finish_now {
                done(SystemAppearanceRead {
                    request,
                    color,
                    motion,
                });
            }
        })
    };
    let timeout_finish = Rc::clone(&finish);
    let timeout_state = Arc::clone(&state);
    let timer = glib::timeout_add_local_once(READ_TIMEOUT, move || {
        let (should_cancel, cancellable) = {
            let mut state = timeout_state.lock().expect("portal read state");
            state.timer = None;
            (!state.finished, state.cancellable.clone())
        };
        cancellable.cancel();
        if should_cancel {
            timeout_finish(Observed::Unknown);
        }
    });
    state.lock().expect("portal read state").timer = Some(timer);
    {
        let state = Arc::clone(&state);
        cancel.on_cancel(move || {
            let cancellable = state.lock().expect("portal read state").cancellable.clone();
            cancellable.cancel();
        });
    }
    if cancel.is_cancelled() {
        finish(Observed::Unknown);
        return;
    }
    let cancellable = state.lock().expect("portal read state").cancellable.clone();
    let state = Arc::clone(&state);
    connect_bus(
        address.as_deref(),
        Some(cancellable.clone()),
        move |connection| {
            let Ok(connection) = connection else {
                finish(Observed::Unknown);
                return;
            };
            let parameters = (APPEARANCE_NS, COLOR_KEY).to_variant();
            let reply_finish = Rc::clone(&finish);
            let call_cancellable = state.lock().expect("portal read state").cancellable.clone();
            connection.call(
                Some(PORTAL_BUS),
                PORTAL_PATH,
                PORTAL_SETTINGS,
                "ReadOne",
                Some(&parameters),
                None,
                gio::DBusCallFlags::NONE,
                READ_TIMEOUT.as_millis() as i32,
                Some(&call_cancellable),
                move |reply| {
                    let color = reply
                        .ok()
                        .map(|reply| parse_read_reply(&reply))
                        .unwrap_or(Observed::Unknown);
                    reply_finish(color);
                },
            );
        },
    );
}

fn parse_read_reply(reply: &glib::Variant) -> Observed<SystemColor> {
    let Some((returned,)) = reply.get::<(glib::Variant,)>() else {
        return Observed::Unknown;
    };
    parse_returned_variant(&returned)
}

fn parse_returned_variant(variant: &glib::Variant) -> Observed<SystemColor> {
    let value = if variant.type_().as_str() == "v" {
        let Some(inner) = variant.get::<glib::Variant>() else {
            return Observed::Unknown;
        };
        inner
    } else {
        variant.clone()
    };
    if value.type_().as_str() != "u" {
        return Observed::Unknown;
    }
    let Some(raw) = value.get::<u32>() else {
        return Observed::Unknown;
    };
    match raw {
        0 => Observed::Known(SystemColor::NoPreference),
        1 => Observed::Known(SystemColor::Dark),
        2 => Observed::Known(SystemColor::Light),
        _ => Observed::Unknown,
    }
}

pub(super) fn watch(
    callback: Rc<dyn Fn()>,
    closed: Arc<AtomicBool>,
    address: Option<String>,
    status: Rc<dyn Fn(bool)>,
) -> Rc<dyn Fn()> {
    let subscriptions: Rc<RefCell<Vec<gio::SignalSubscription>>> =
        Rc::new(RefCell::new(Vec::new()));
    let subscriptions_for_close = Rc::clone(&subscriptions);
    let close = move || {
        // Dropping a SignalSubscription unsubscribes from the bus.
        subscriptions_for_close.borrow_mut().clear();
    };
    let closed_for_setup = Arc::clone(&closed);
    let subscriptions_for_setup = Rc::clone(&subscriptions);
    let callback_for_setup = Rc::clone(&callback);
    connect_bus(address.as_deref(), None, move |connection| {
        if closed_for_setup.load(Ordering::SeqCst) {
            status(false);
            return;
        }
        let Ok(connection) = connection else {
            status(false);
            return;
        };
        let changed = Rc::clone(&callback_for_setup);
        let subscription = connection.subscribe_to_signal(
            None,
            Some(PORTAL_SETTINGS),
            Some("SettingChanged"),
            Some(PORTAL_PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |_| changed(),
        );
        subscriptions_for_setup.borrow_mut().push(subscription);
        let changed = Rc::clone(&callback_for_setup);
        let subscription = connection.subscribe_to_signal(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            Some(PORTAL_BUS),
            gio::DBusSignalFlags::NONE,
            move |_| changed(),
        );
        subscriptions_for_setup.borrow_mut().push(subscription);
        if closed_for_setup.load(Ordering::SeqCst) {
            subscriptions_for_setup.borrow_mut().clear();
            status(false);
        } else {
            status(true);
        }
    });
    Rc::new(close)
}

fn connect_bus(
    address: Option<&str>,
    cancellable: Option<gio::Cancellable>,
    callback: impl FnOnce(Result<gio::DBusConnection, glib::Error>) + 'static,
) {
    match address {
        Some(address) => {
            let flags = gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
            gio::DBusConnection::for_address(
                address,
                flags,
                None::<&gio::DBusAuthObserver>,
                cancellable.as_ref(),
                callback,
            );
        }
        None => gio::bus_get(gio::BusType::Session, cancellable.as_ref(), callback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_portal_values_and_rejects_unknown_or_wrong_types() {
        assert_eq!(
            parse_read_reply(&(0u32.to_variant(),).to_variant()),
            Observed::Known(SystemColor::NoPreference)
        );
        assert_eq!(
            parse_read_reply(&(1u32.to_variant(),).to_variant()),
            Observed::Known(SystemColor::Dark)
        );
        assert_eq!(
            parse_read_reply(&(2u32.to_variant(),).to_variant()),
            Observed::Known(SystemColor::Light)
        );
        assert_eq!(
            parse_read_reply(&(99u32.to_variant(),).to_variant()),
            Observed::Unknown
        );
        assert_eq!(
            parse_read_reply(&("dark".to_variant(),).to_variant()),
            Observed::Unknown
        );
        assert_eq!(parse_read_reply(&0u32.to_variant()), Observed::Unknown);
    }
}
