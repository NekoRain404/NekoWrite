//! App-local locale runtime. It owns the only mutable preference and published
//! snapshot; settings persistence is a separate, later step.

use std::sync::Arc;

use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{
    CatalogSet, LanguageTag, LocalePreference, Message, RenderError, ResolvedCatalog,
};
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{SystemLocalePort, SystemLocaleRead};
use nsh_core::element::{blocking, spawn};
use nsh_core::prelude::*;

use crate::snapshot::LocaleSnapshot;

struct Runtime {
    port: Arc<dyn SystemLocalePort>,
    catalogs: Arc<CatalogSet>,
    preference: LocalePreference,
    system_resolved: ResolvedCatalog,
    ticket: u64,
    cancel: Option<SettingsCancelFlag>,
    in_flight: bool,
    reread: bool,
    alive: bool,
}

#[derive(Clone, Copy)]
pub struct LocaleService {
    snapshot: Signal<LocaleSnapshot>,
    runtime: Stored<Runtime>,
    task_owner: Owner,
}

impl LocaleService {
    pub(crate) fn new(port: Arc<dyn SystemLocalePort>) -> Self {
        let catalogs = builtin_catalogs().expect("built-in localization catalogs validate");
        Self::with_catalogs(port, catalogs)
    }

    pub(crate) fn with_catalogs(port: Arc<dyn SystemLocalePort>, catalogs: CatalogSet) -> Self {
        let bootstrap = LocaleSnapshot::bootstrap();
        let system_resolved = bootstrap
            .system_resolved(&catalogs)
            .unwrap_or_else(|_| bootstrap.resolved_catalog());
        let service = Self {
            snapshot: signal(bootstrap),
            runtime: stored(Runtime {
                port,
                catalogs: Arc::new(catalogs),
                preference: LocalePreference::System,
                system_resolved,
                ticket: 0,
                cancel: None,
                in_flight: false,
                reread: false,
                alive: true,
            }),
            task_owner: Owner::current(),
        };
        service.refresh_manual();
        service
    }

    pub fn snapshot_signal(&self) -> Signal<LocaleSnapshot> {
        self.snapshot
    }

    pub fn snapshot(&self) -> LocaleSnapshot {
        self.snapshot.get_untracked()
    }

    pub fn preference(&self) -> LocalePreference {
        self.runtime.with(|runtime| runtime.preference.clone())
    }

    pub fn select_manual(&self, preference: LocalePreference) -> bool {
        self.adopt(preference)
    }

    pub fn adopt_persisted(&self, preference: LocalePreference) -> bool {
        self.adopt(preference)
    }

    fn adopt(&self, preference: LocalePreference) -> bool {
        let noop = self.runtime.with(|runtime| {
            runtime.alive
                && preference == LocalePreference::System
                && runtime.preference == LocalePreference::System
        });
        if noop {
            return true;
        }
        let setup = self.runtime.with(|runtime| {
            if !runtime.alive {
                return None;
            }
            let resolved = match &preference {
                LocalePreference::Explicit(tag) => runtime.catalogs.resolve(tag).ok()?,
                LocalePreference::System => runtime.system_resolved.clone(),
            };
            Some((runtime.catalogs.clone(), resolved))
        });
        let Some((_catalogs, resolved)) = setup else {
            return false;
        };
        self.invalidate_read();
        if !self.publish(preference.clone(), resolved) {
            return false;
        }
        self.runtime
            .with(|runtime| runtime.preference = preference.clone());
        if preference == LocalePreference::System {
            self.refresh_manual();
        }
        true
    }

    pub fn reset_to_system(&self) {
        let _ = self.adopt(LocalePreference::System);
    }

    /// Explicit foreground/Refresh action. Only System preference reacts.
    pub fn refresh_manual(&self) {
        if self.preference() != LocalePreference::System {
            return;
        }
        let setup = self.runtime.with(|runtime| {
            if !runtime.alive {
                return None;
            }
            if runtime.in_flight {
                runtime.reread = true;
                return None;
            }
            runtime.ticket = runtime.ticket.wrapping_add(1);
            let cancel = SettingsCancelFlag::new();
            runtime.cancel = Some(cancel.clone());
            runtime.in_flight = true;
            Some((runtime.port.clone(), runtime.ticket, cancel))
        });
        let Some((port, ticket, cancel)) = setup else {
            return;
        };
        let service = *self;
        let worker = blocking(move || port.read(&cancel));
        self.task_owner.run(move || {
            spawn(async move {
                let outcome = worker.await.unwrap_or(SystemLocaleRead::Unavailable);
                service.finish_read(ticket, outcome);
            });
        });
    }

    pub fn dispose(&self) {
        self.runtime.with(|runtime| {
            runtime.alive = false;
            runtime.ticket = runtime.ticket.wrapping_add(1);
            runtime.reread = false;
            runtime.in_flight = false;
            if let Some(cancel) = runtime.cancel.take() {
                cancel.cancel();
            }
        });
    }

    fn invalidate_read(&self) {
        self.runtime.with(|runtime| {
            runtime.ticket = runtime.ticket.wrapping_add(1);
            runtime.reread = false;
            runtime.in_flight = false;
            if let Some(cancel) = runtime.cancel.take() {
                cancel.cancel();
            }
        });
    }

    fn finish_read(&self, ticket: u64, outcome: SystemLocaleRead) {
        let setup = self.runtime.with(|runtime| {
            if !runtime.alive
                || ticket != runtime.ticket
                || runtime.preference != LocalePreference::System
            {
                return None;
            }
            runtime.in_flight = false;
            runtime.cancel = None;
            if matches!(
                outcome,
                SystemLocaleRead::Unavailable | SystemLocaleRead::Cancelled
            ) {
                runtime.reread = false;
                return None;
            }
            if runtime.reread {
                runtime.reread = false;
                return Some((None, runtime.catalogs.clone()));
            }
            Some((Some(outcome), runtime.catalogs.clone()))
        });
        let Some((outcome, catalogs)) = setup else {
            return;
        };
        let Some(outcome) = outcome else {
            self.refresh_manual();
            return;
        };
        let resolved = match outcome {
            SystemLocaleRead::Candidates(candidates) => {
                catalogs.resolve_system_candidates(&candidates)
            }
            SystemLocaleRead::NoPreference => {
                let en = LanguageTag::parse("en").expect("english");
                catalogs.resolve_system_candidates(&[en])
            }
            SystemLocaleRead::Unavailable | SystemLocaleRead::Cancelled => return,
        };
        let Ok(resolved) = resolved else {
            return;
        };
        self.runtime.with(|runtime| {
            runtime.system_resolved = resolved.clone();
        });
        self.publish(LocalePreference::System, resolved);
    }

    fn publish(&self, preference: LocalePreference, resolved: ResolvedCatalog) -> bool {
        let current = self.snapshot.get_untracked();
        let candidate = LocaleSnapshot::from_resolved(
            current.generation(),
            preference.clone(),
            resolved.clone(),
        );
        if candidate == current {
            return true;
        }
        match current.advance(preference, resolved) {
            Some(next) => {
                self.snapshot.set(next);
                true
            }
            None => false,
        }
    }
}

pub fn render(snapshot: &LocaleSnapshot, message: &Message) -> String {
    snapshot
        .render(message)
        .unwrap_or_else(|error: RenderError| match error {
            RenderError::MissingCritical(_) => "[unavailable]".to_owned(),
            RenderError::Arguments(_) => "[unavailable]".to_owned(),
        })
}
