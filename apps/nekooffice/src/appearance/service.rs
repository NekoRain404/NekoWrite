//! Runtime appearance service: owns the coordinator, the single OS read
//! pipeline and the immutable snapshot signal. Root/settings failures never
//! stop this service; only window disposal closes the OS subscription.

use std::rc::Rc;
use std::sync::Arc;

use nekooffice_appearance::{
    AppearancePreference, ColorSchemeChoice, EffectiveScheme, ThemeCatalog, ThemeCoordinator,
    ThemeError, ThemeId, ThemeSnapshot,
};
use nekooffice_platform::system_appearance::{
    AppearanceCancel, AppearanceReadRequest, SubscriptionStatus, SystemAppearancePort,
    SystemAppearancePortError, SystemAppearanceRead, SystemAppearanceWatch,
};
use nsh_core::prelude::*;

struct Runtime {
    port: Arc<dyn SystemAppearancePort>,
    coordinator: ThemeCoordinator,
    watch: Option<Box<dyn SystemAppearanceWatch>>,
    watch_ticket: u64,
    ticket: u64,
    in_flight_ticket: Option<u64>,
    pending: bool,
    cancel: Option<AppearanceCancel>,
    disposed: bool,
    applied_scheme: Option<EffectiveScheme>,
}

#[derive(Clone, Copy)]
pub struct AppearanceService {
    snapshot: Signal<ThemeSnapshot>,
    runtime: Stored<Runtime>,
}

impl AppearanceService {
    pub fn new(port: Arc<dyn SystemAppearancePort>) -> Self {
        let catalog = ThemeCatalog::builtin().unwrap_or_else(|_| ThemeCatalog::empty());
        let coordinator = ThemeCoordinator::new(catalog);
        let bootstrap = coordinator.snapshot().clone();
        let service = Self {
            snapshot: signal(bootstrap),
            runtime: stored(Runtime {
                port,
                coordinator,
                watch: None,
                watch_ticket: 0,
                ticket: 0,
                in_flight_ticket: None,
                pending: false,
                cancel: None,
                disposed: false,
                applied_scheme: None,
            }),
        };
        service.sync_window_scheme();
        service.ensure_watch();
        service.trigger_read();
        service
    }

    pub fn snapshot_signal(&self) -> Signal<ThemeSnapshot> {
        self.snapshot
    }

    pub fn snapshot(&self) -> ThemeSnapshot {
        self.snapshot.get_untracked()
    }

    pub fn preference(&self) -> AppearancePreference {
        self.snapshot().requested
    }

    pub fn select_color(&self, choice: ColorSchemeChoice) -> Result<bool, ThemeError> {
        let result = self
            .runtime
            .with(|runtime| runtime.coordinator.select_color(choice));
        self.publish(result)
    }

    pub fn select_theme(&self, theme_id: ThemeId) -> Result<bool, ThemeError> {
        let result = self
            .runtime
            .with(|runtime| runtime.coordinator.select_theme(theme_id));
        self.publish(result)
    }

    pub fn adopt_persisted(&self, preference: AppearancePreference) -> Result<bool, ThemeError> {
        let result = self
            .runtime
            .with(|runtime| runtime.coordinator.adopt_persisted(preference));
        self.publish(result)
    }

    pub fn adopt_persisted_fields(
        &self,
        theme_id: Option<ThemeId>,
        color_scheme: Option<ColorSchemeChoice>,
    ) -> Result<bool, ThemeError> {
        let result = self.runtime.with(|runtime| {
            runtime
                .coordinator
                .adopt_persisted_fields(theme_id, color_scheme)
        });
        self.publish(result)
    }

    /// Root loss resets only the session preference. OS reads and watch stay
    /// active so effective color and reduced-motion rules keep following OS.
    pub fn reset_to_default(&self) -> Result<bool, ThemeError> {
        let result = self
            .runtime
            .with(|runtime| runtime.coordinator.reset_to_default());
        self.publish(result)
    }

    /// Foreground/Refresh entry: re-arm a failed watch and unconditionally
    /// issue a new read of both sources, regardless of manual color choice.
    pub fn refresh_manual(&self) {
        // Recreate the subscription on foreground so a watch whose transport
        // failed asynchronously (for example a portal that appeared later) is
        // rebuilt rather than silently left degraded.
        let previous = self.runtime.with(|runtime| {
            runtime.watch_ticket = runtime.watch_ticket.wrapping_add(1);
            runtime.watch.take()
        });
        if let Some(watch) = previous {
            watch.close();
        }
        self.ensure_watch();
        self.trigger_read();
    }

    pub fn dispose(&self) {
        let (cancel, watch) = self.runtime.with(|runtime| {
            if runtime.disposed {
                return (None, None);
            }
            runtime.disposed = true;
            runtime.ticket = runtime.ticket.wrapping_add(1);
            runtime.watch_ticket = runtime.watch_ticket.wrapping_add(1);
            runtime.pending = false;
            runtime.in_flight_ticket = None;
            (runtime.cancel.take(), runtime.watch.take())
        });
        if let Some(watch) = watch {
            watch.close();
        }
        if let Some(cancel) = cancel {
            cancel.cancel();
        }
    }

    fn ensure_watch(&self) {
        let setup = self.runtime.with(|runtime| {
            if runtime.disposed || runtime.watch.is_some() {
                None
            } else {
                runtime.watch_ticket = runtime.watch_ticket.wrapping_add(1);
                Some((runtime.port.clone(), runtime.watch_ticket))
            }
        });
        let Some((port, watch_ticket)) = setup else {
            return;
        };
        let service = *self;
        let changed = Rc::new(move || service.trigger_watch_read(watch_ticket));
        // Do not hold the runtime borrow while calling into the OS port: a
        // synchronous change hint must be allowed to invalidate/read safely.
        let result = port.watch(changed);
        let stale = self.runtime.with(|runtime| {
            runtime.disposed || runtime.watch.is_some() || runtime.watch_ticket != watch_ticket
        });
        if stale {
            if let Ok(watch) = result {
                watch.close();
            }
            return;
        }
        match result {
            Ok(watch) => {
                let listener = Rc::new(move |status: SubscriptionStatus| {
                    service.apply_subscription_status(watch_ticket, status);
                });
                watch.set_status_listener(listener);
                self.runtime.with(|runtime| runtime.watch = Some(watch));
            }
            Err(SystemAppearancePortError::Unavailable) => {
                let result = self
                    .runtime
                    .with(|runtime| runtime.coordinator.set_subscription_available(false));
                let _ = self.publish(result);
            }
        }
    }

    fn trigger_watch_read(&self, watch_ticket: u64) {
        let current = self
            .runtime
            .with(|runtime| !runtime.disposed && runtime.watch_ticket == watch_ticket);
        if current {
            self.trigger_read();
        }
    }

    fn apply_subscription_status(&self, watch_ticket: u64, status: SubscriptionStatus) {
        let current = self
            .runtime
            .with(|runtime| !runtime.disposed && runtime.watch_ticket == watch_ticket);
        if !current {
            return;
        }
        let result = self.runtime.with(|runtime| {
            runtime
                .coordinator
                .set_subscription_available(matches!(status, SubscriptionStatus::Active))
        });
        let _ = self.publish(result);
    }

    fn trigger_read(&self) {
        let start_now = self.runtime.with(|runtime| {
            if runtime.disposed {
                return None;
            }
            runtime.ticket = runtime.ticket.wrapping_add(1);
            if runtime.in_flight_ticket.is_some() {
                runtime.pending = true;
                return None;
            }
            Some(runtime.ticket)
        });
        let old_cancel = if start_now.is_none() {
            self.runtime.with(|runtime| runtime.cancel.take())
        } else {
            None
        };
        if let Some(cancel) = old_cancel {
            cancel.cancel();
        }
        if let Some(ticket) = start_now {
            self.start_read(ticket);
        }
    }

    fn start_read(&self, ticket: u64) {
        let setup = self.runtime.with(|runtime| {
            if runtime.disposed {
                return None;
            }
            let cancel = AppearanceCancel::new();
            runtime.in_flight_ticket = Some(ticket);
            runtime.pending = false;
            runtime.cancel = Some(cancel.clone());
            Some((runtime.port.clone(), cancel))
        });
        let Some((port, cancel)) = setup else {
            return;
        };
        let service = *self;
        let done = Rc::new(move |result: SystemAppearanceRead| service.finish_read(result));
        port.read(AppearanceReadRequest::new(ticket), cancel, done);
    }

    fn finish_read(&self, result: SystemAppearanceRead) {
        let request = result.request.get();
        enum Finish {
            Stale,
            Restart,
            Current(Result<bool, ThemeError>),
        }
        let finish = self.runtime.with(|runtime| {
            if runtime.disposed || runtime.in_flight_ticket != Some(request) {
                return Finish::Stale;
            }
            runtime.in_flight_ticket = None;
            runtime.cancel = None;
            if request != runtime.ticket || runtime.pending {
                return Finish::Restart;
            }
            Finish::Current(
                runtime
                    .coordinator
                    .apply_system_read(result.color, result.motion),
            )
        });
        match finish {
            Finish::Stale => {}
            Finish::Restart => {
                let ticket = self.runtime.with(|runtime| {
                    if runtime.disposed {
                        return None;
                    }
                    runtime.pending = false;
                    Some(runtime.ticket)
                });
                if let Some(ticket) = ticket {
                    self.start_read(ticket);
                }
            }
            Finish::Current(outcome) => {
                let _ = self.publish(outcome);
            }
        }
    }

    fn publish(&self, result: Result<bool, ThemeError>) -> Result<bool, ThemeError> {
        let changed = result?;
        if !changed {
            return Ok(false);
        }
        let snapshot = self
            .runtime
            .with(|runtime| runtime.coordinator.snapshot().clone());
        if self.snapshot.get_untracked() != snapshot {
            self.snapshot.set(snapshot.clone());
        }
        self.sync_window_scheme_from(&snapshot);
        Ok(true)
    }

    fn sync_window_scheme(&self) {
        let snapshot = self.snapshot.get_untracked();
        self.sync_window_scheme_from(&snapshot);
    }

    fn sync_window_scheme_from(&self, snapshot: &ThemeSnapshot) {
        let previous = self
            .runtime
            .with(|runtime| runtime.applied_scheme.replace(snapshot.effective_scheme));
        if previous == Some(snapshot.effective_scheme) {
            return;
        }
        let appearance = match snapshot.effective_scheme {
            EffectiveScheme::Light => Appearance::Light,
            EffectiveScheme::Dark => Appearance::Dark,
        };
        set_color_scheme(appearance);
    }
}
