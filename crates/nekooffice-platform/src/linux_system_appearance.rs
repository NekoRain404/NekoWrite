//! Linux adapter for the OS-neutral system appearance port. Color comes only
//! from the XDG desktop portal; motion comes from read-only GtkSettings (and
//! an explicit GNOME GSettings source). The adapter never writes a preference.
//!
//! NSH runs app logic on its engine thread while GTK/Gio live on the GLib
//! main thread. Production reads and watches are marshalled there; callbacks
//! return to the engine thread before touching app signals.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_platform_linux::gtk4::glib::MainContext;
use nsh_platform_linux::gtk4::glib::thread_guard::ThreadGuard;

use crate::system_appearance::{
    AppearanceCancel, AppearanceReadRequest, SubscriptionStatus, SystemAppearancePort,
    SystemAppearancePortError, SystemAppearanceRead, SystemAppearanceWatch,
};

mod motion;
mod portal;

type MainClosers = ThreadGuard<Vec<Rc<dyn Fn()>>>;

pub struct LinuxSystemAppearancePort {
    changed_seen: Arc<AtomicBool>,
    session_address: Option<String>,
}

impl LinuxSystemAppearancePort {
    pub fn new() -> Self {
        Self {
            changed_seen: Arc::new(AtomicBool::new(false)),
            session_address: None,
        }
    }

    /// Test-only injection of a private D-Bus session address. Production
    /// always uses the default session bus.
    #[doc(hidden)]
    pub fn with_session_address(address: impl Into<String>) -> Self {
        Self {
            changed_seen: Arc::new(AtomicBool::new(false)),
            session_address: Some(address.into()),
        }
    }
}

impl Default for LinuxSystemAppearancePort {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemAppearancePort for LinuxSystemAppearancePort {
    fn read(
        &self,
        request: AppearanceReadRequest,
        cancel: AppearanceCancel,
        done: Rc<dyn Fn(SystemAppearanceRead)>,
    ) {
        if cancel.is_cancelled() {
            done(SystemAppearanceRead::unknown(request));
            return;
        }
        if self.session_address.is_some() {
            // Private-bus tests already run on a thread that owns the GLib
            // main context and need synchronous registration visibility.
            let motion = motion::read(&self.changed_seen);
            portal::read_color(request, cancel, motion, self.session_address.clone(), done);
            return;
        }
        let (sender, receiver) = mpsc::channel::<SystemAppearanceRead>();
        let changed_seen = Arc::clone(&self.changed_seen);
        let address = self.session_address.clone();
        let cancel_main = cancel.clone();
        let sender_main = sender.clone();
        MainContext::default().invoke(move || {
            if cancel_main.is_cancelled() {
                let _ = sender_main.send(SystemAppearanceRead::unknown(request));
                return;
            }
            let motion = motion::read(&changed_seen);
            let sender_done = sender_main.clone();
            let done_main = Rc::new(move |result: SystemAppearanceRead| {
                let _ = sender_done.send(result);
            });
            portal::read_color(request, cancel_main, motion, address, done_main);
        });
        drop(sender);
        // The GTK main context owns the async timeout; this worker only awaits
        // the result and lets the engine-thread task call `done` safely.
        let worker = nsh_core::element::blocking(move || {
            receiver
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_else(|_| SystemAppearanceRead::unknown(request))
        });
        nsh_core::element::spawn(async move {
            let result = worker
                .await
                .unwrap_or_else(|_| SystemAppearanceRead::unknown(request));
            done(result);
        });
    }

    fn watch(
        &self,
        changed: Rc<dyn Fn()>,
    ) -> Result<Box<dyn SystemAppearanceWatch>, SystemAppearancePortError> {
        let has_gtk = nsh_platform_linux::gtk4::is_initialized();
        let has_bus = self.session_address.is_some()
            || std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some();
        if !has_gtk && !has_bus {
            return Err(SystemAppearancePortError::Unavailable);
        }
        let closed = Arc::new(AtomicBool::new(false));
        let closers: Arc<Mutex<Option<MainClosers>>> = Arc::new(Mutex::new(None));
        let feedback = Rc::new(RefCell::new(WatchFeedback::default()));
        let direct = self.session_address.is_some();
        if direct {
            let combined = Rc::clone(&changed);
            let mut list = motion::watch(Arc::clone(&self.changed_seen), Rc::clone(&combined));
            let motion_ok = !list.is_empty();
            let reported = Rc::new(Cell::new(false));
            let feedback_status = Rc::clone(&feedback);
            let closed_status = Arc::clone(&closed);
            let status = Rc::new(move |portal_ok: bool| {
                if reported.replace(true) || closed_status.load(Ordering::SeqCst) {
                    return;
                }
                apply_status(&feedback_status, combined_status(motion_ok, portal_ok));
            });
            list.push(portal::watch(
                combined,
                Arc::clone(&closed),
                self.session_address.clone(),
                status,
            ));
            *closers.lock().expect("appearance watch closers") = Some(ThreadGuard::new(list));
        } else {
            let (sender, receiver) = mpsc::channel::<WatchEvent>();
            let receiver = Arc::new(Mutex::new(receiver));
            let changed_engine = Rc::clone(&changed);
            let feedback_engine = Rc::clone(&feedback);
            nsh_core::element::spawn(async move {
                loop {
                    let receiver = Arc::clone(&receiver);
                    let wait = nsh_core::element::blocking(move || {
                        receiver.lock().expect("appearance watch receiver").recv()
                    });
                    match wait.await {
                        Ok(Ok(WatchEvent::Changed)) => changed_engine(),
                        Ok(Ok(WatchEvent::Status(status))) => {
                            apply_status(&feedback_engine, status)
                        }
                        _ => break,
                    }
                }
            });
            let changed_seen = Arc::clone(&self.changed_seen);
            let closed_main = Arc::clone(&closed);
            let closers_main = Arc::clone(&closers);
            let address = self.session_address.clone();
            MainContext::default().invoke(move || {
                if closed_main.load(Ordering::SeqCst) {
                    return;
                }
                let wake_sender = sender.clone();
                let wake: Rc<dyn Fn()> = Rc::new(move || {
                    let _ = wake_sender.send(WatchEvent::Changed);
                });
                let mut list = motion::watch(changed_seen, Rc::clone(&wake));
                let motion_ok = !list.is_empty();
                let reported = Rc::new(Cell::new(false));
                let status = Rc::new(move |portal_ok: bool| {
                    if reported.replace(true) {
                        return;
                    }
                    let _ = sender.send(WatchEvent::Status(combined_status(motion_ok, portal_ok)));
                });
                list.push(portal::watch(
                    Rc::clone(&wake),
                    Arc::clone(&closed_main),
                    address,
                    status,
                ));
                if closed_main.load(Ordering::SeqCst) {
                    for closer in &list {
                        closer();
                    }
                } else {
                    *closers_main.lock().expect("appearance watch closers") =
                        Some(ThreadGuard::new(list));
                }
            });
        }
        Ok(Box::new(LinuxSystemAppearanceWatch {
            closed,
            closers,
            direct,
            feedback,
        }))
    }
}

enum WatchEvent {
    Changed,
    Status(SubscriptionStatus),
}

#[derive(Default)]
struct WatchFeedback {
    listener: Option<Rc<dyn Fn(SubscriptionStatus)>>,
    latest: Option<SubscriptionStatus>,
}

fn combined_status(motion_ok: bool, portal_ok: bool) -> SubscriptionStatus {
    match (motion_ok, portal_ok) {
        (true, true) => SubscriptionStatus::Active,
        (false, false) => SubscriptionStatus::Unavailable,
        _ => SubscriptionStatus::Partial,
    }
}

fn apply_status(feedback: &Rc<RefCell<WatchFeedback>>, status: SubscriptionStatus) {
    let listener = {
        let mut feedback = feedback.borrow_mut();
        feedback.latest = Some(status);
        feedback.listener.clone()
    };
    if let Some(listener) = listener {
        listener(status);
    }
}
struct LinuxSystemAppearanceWatch {
    closed: Arc<AtomicBool>,
    closers: Arc<Mutex<Option<MainClosers>>>,
    direct: bool,
    feedback: Rc<RefCell<WatchFeedback>>,
}

impl LinuxSystemAppearanceWatch {
    fn schedule_close(&self) {
        let closers = Arc::clone(&self.closers);
        let close_now = move || {
            let taken = closers.lock().expect("appearance watch closers").take();
            if let Some(list) = taken {
                let list = list.into_inner();
                for closer in &list {
                    closer();
                }
            }
        };
        if self.direct {
            close_now();
        } else {
            MainContext::default().invoke(close_now);
        }
    }
}

impl SystemAppearanceWatch for LinuxSystemAppearanceWatch {
    fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.schedule_close();
    }

    fn set_status_listener(&self, listener: Rc<dyn Fn(SubscriptionStatus)>) {
        let latest = {
            let mut feedback = self.feedback.borrow_mut();
            feedback.listener = Some(Rc::clone(&listener));
            feedback.latest
        };
        if let Some(status) = latest {
            listener(status);
        }
    }
}

impl Drop for LinuxSystemAppearanceWatch {
    fn drop(&mut self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            self.schedule_close();
        }
    }
}
