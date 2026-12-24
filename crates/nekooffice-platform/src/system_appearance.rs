//! OS-neutral appearance preference source. Reads and change hints only; this
//! port deliberately exposes no setter. GTK/Gio work is marshalled to the
//! platform main context by adapters, while `read` completion and watch
//! callbacks are delivered on the engine/UI thread that invoked the port.
//! Callbacks may be late after cancellation or watch close; the consumer
//! rejects them by request/watch generation.

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use nekooffice_appearance::{Observed, SystemColor, SystemMotion};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AppearanceReadRequest(u64);

impl AppearanceReadRequest {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Best-effort cancellation for an in-flight OS read. Correctness never
/// depends on the backend stopping promptly.
#[derive(Clone, Default)]
pub struct AppearanceCancel {
    state: Arc<Mutex<CancelState>>,
}

#[derive(Default)]
struct CancelState {
    cancelled: bool,
    callbacks: Vec<Arc<dyn Fn() + Send + Sync>>,
}

impl AppearanceCancel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_cancelled(&self) -> bool {
        self.state.lock().expect("appearance cancel lock").cancelled
    }

    pub fn on_cancel(&self, callback: impl Fn() + Send + Sync + 'static) {
        let callback = Arc::new(callback);
        let already = {
            let mut state = self.state.lock().expect("appearance cancel lock");
            if state.cancelled {
                true
            } else {
                state.callbacks.push(callback.clone());
                false
            }
        };
        if already {
            callback();
        }
    }

    pub fn cancel(&self) {
        let callbacks = {
            let mut state = self.state.lock().expect("appearance cancel lock");
            if state.cancelled {
                return;
            }
            state.cancelled = true;
            std::mem::take(&mut state.callbacks)
        };
        for callback in callbacks {
            callback();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemAppearanceRead {
    pub request: AppearanceReadRequest,
    pub color: Observed<SystemColor>,
    pub motion: Observed<SystemMotion>,
}

impl SystemAppearanceRead {
    pub const fn unknown(request: AppearanceReadRequest) -> Self {
        Self {
            request,
            color: Observed::Unknown,
            motion: Observed::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemAppearancePortError {
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubscriptionStatus {
    /// Both color and motion change sources are subscribed.
    Active,
    /// One source subscribed; the other is unavailable and the UI warns.
    Partial,
    /// No change source subscribed; a foreground/retry may try again.
    Unavailable,
}

pub trait SystemAppearanceWatch {
    fn close(&self);

    /// Registers the engine-thread status listener. Backends with asynchronous
    /// setup report their actual result later; simple/fake watches are already
    /// active. A listener registered after the first result receives it once.
    fn set_status_listener(&self, listener: Rc<dyn Fn(SubscriptionStatus)>) {
        listener(SubscriptionStatus::Active);
    }
}

pub trait SystemAppearancePort: Send + Sync {
    /// Always invokes `done` once on the engine/UI thread, including
    /// cancellation and timeout (as Unknown). Late results are still rejected
    /// by callers.
    fn read(
        &self,
        request: AppearanceReadRequest,
        cancel: AppearanceCancel,
        done: Rc<dyn Fn(SystemAppearanceRead)>,
    );

    /// A change hint carries no values; consumers re-read both sources.
    fn watch(
        &self,
        changed: Rc<dyn Fn()>,
    ) -> Result<Box<dyn SystemAppearanceWatch>, SystemAppearancePortError>;
}

/// Fail-closed default for tests and non-production composition. A read
/// completes immediately with Unknown fields; watching is unavailable.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnavailableSystemAppearancePort;

impl SystemAppearancePort for UnavailableSystemAppearancePort {
    fn read(
        &self,
        request: AppearanceReadRequest,
        cancel: AppearanceCancel,
        done: Rc<dyn Fn(SystemAppearanceRead)>,
    ) {
        let _ = cancel;
        done(SystemAppearanceRead::unknown(request));
    }

    fn watch(
        &self,
        _changed: Rc<dyn Fn()>,
    ) -> Result<Box<dyn SystemAppearanceWatch>, SystemAppearancePortError> {
        Err(SystemAppearancePortError::Unavailable)
    }
}
