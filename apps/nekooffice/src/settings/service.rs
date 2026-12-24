//! Settings service root lifecycle and pure queue orchestration. The guarded
//! platform port is only held behind RootSession's consumer lease; write and
//! reconciliation completion live in the private `write` submodule.

use std::rc::Rc;
use std::sync::Arc;

use nekooffice_localization::LocalePreference;
use nekooffice_platform::settings::{
    ColorSchemeChoice, SettingsCancelFlag, SettingsConfirmed, SettingsDecodeError,
    SettingsDocument, SettingsField, SettingsFileRefusal, SettingsGeneration, SettingsQueue,
    SettingsReadOutcome, SettingsRootEpoch, SettingsTransition, SettingsWriteBaseline,
    SettingsWriteOutcome, SettingsWritePlan,
};
use nsh_core::element::{blocking, spawn};
use nsh_core::prelude::*;

use super::root_link;
use super::status::SettingsStatusKind;
use crate::localization::LocaleService;
use crate::route::HOME_ROUTE_ID;
use crate::startup_migration::root_session::{RootSession, SettingsConsumerGuard};

mod locale;
mod write;

struct ActiveRoot {
    guard: Arc<SettingsConsumerGuard>,
    root_epoch: SettingsRootEpoch,
    root_generation: u64,
    queue: Option<SettingsQueue>,
}

struct Runtime {
    session: Stored<RootSession>,
    on_stale: Rc<dyn Fn()>,
    on_unsafe: Rc<dyn Fn()>,
    active: Option<ActiveRoot>,
    ticket: u64,
    cancel: Option<SettingsCancelFlag>,
}

#[derive(Clone, Copy)]
pub(crate) struct SettingsUi {
    pub(crate) status: Signal<SettingsStatusKind>,
    pub(crate) choice: Signal<ColorSchemeChoice>,
    pub(crate) retry: Signal<bool>,
    pub(crate) locale_status: Signal<SettingsStatusKind>,
    pub(crate) locale_retry: Signal<bool>,
    locale: LocaleService,
    pub(crate) panel_visible: Signal<bool>,
    pub(crate) panel_open: Signal<bool>,
    pub(crate) current_route: Signal<&'static str>,
    runtime: Stored<Runtime>,
    task_owner: Owner,
}

impl SettingsUi {
    pub(crate) fn new(
        session: Stored<RootSession>,
        panel_open: Signal<bool>,
        current_route: Signal<&'static str>,
        on_stale: Rc<dyn Fn()>,
        on_unsafe: Rc<dyn Fn()>,
        locale: LocaleService,
    ) -> Self {
        Self {
            status: signal(SettingsStatusKind::RootUnavailable),
            choice: signal(ColorSchemeChoice::System),
            retry: signal(false),
            locale_status: signal(SettingsStatusKind::RootUnavailable),
            locale_retry: signal(false),
            locale,
            panel_visible: signal(false),
            panel_open,
            current_route,
            runtime: stored(Runtime {
                session,
                on_stale,
                on_unsafe,
                active: None,
                ticket: 0,
                cancel: None,
            }),
            task_owner: Owner::current(),
        }
    }

    pub(crate) fn open_panel(&self) {
        self.panel_visible.set(true);
        self.panel_open.set(true);
        self.current_route.set(HOME_ROUTE_ID);
    }

    pub(crate) fn close_panel(&self) {
        self.panel_visible.set(false);
        self.panel_open.set(false);
        self.current_route.set(HOME_ROUTE_ID);
    }

    pub(crate) fn hide_panel(&self) {
        self.panel_visible.set(false);
    }

    pub(super) fn set_status(&self, kind: SettingsStatusKind, retry: bool) {
        self.status.set(kind);
        self.retry.set(retry);
    }

    pub(super) fn set_locale_status(&self, kind: SettingsStatusKind, retry: bool) {
        self.locale_status.set(kind);
        self.locale_retry.set(retry);
    }

    pub(super) fn apply_appearance(&self, choice: ColorSchemeChoice) {
        self.choice.set(choice);
        let appearance = match choice {
            ColorSchemeChoice::System => Appearance::System,
            ColorSchemeChoice::Light => Appearance::Light,
            ColorSchemeChoice::Dark => Appearance::Dark,
        };
        set_color_scheme(appearance);
    }

    pub(super) fn set_system(&self) {
        self.apply_appearance(ColorSchemeChoice::System);
    }

    pub(super) fn stop_active(&self) {
        let cancel = self.runtime.with(|runtime| {
            runtime.ticket = runtime.ticket.wrapping_add(1);
            runtime.active = None;
            runtime.cancel.take()
        });
        if let Some(cancel) = cancel {
            cancel.cancel();
        }
    }

    pub(super) fn clear_operation(&self, ticket: u64) {
        self.runtime.with(|runtime| {
            if runtime.ticket == ticket {
                runtime.cancel = None;
            }
        });
    }

    pub(super) fn operation_current(&self, ticket: u64) -> bool {
        self.runtime
            .with(|runtime| runtime.ticket == ticket && runtime.active.is_some())
    }

    pub(super) fn enter_read_only(&self, kind: SettingsStatusKind, stale: bool, unsafe_root: bool) {
        self.stop_active();
        self.set_system();
        self.locale.reset_to_system();
        self.set_status(kind, false);
        self.set_locale_status(kind, false);
        let callbacks = self
            .runtime
            .with(|runtime| (runtime.on_stale.clone(), runtime.on_unsafe.clone()));
        if stale {
            (callbacks.0)();
        }
        if unsafe_root {
            (callbacks.1)();
        }
    }

    pub(crate) fn sync_presentation(&self, ready: bool) {
        let generation = if ready {
            let session = self.runtime.with(|runtime| runtime.session);
            root_link::ready_generation(session)
        } else {
            None
        };
        self.sync_root(generation);
    }

    fn sync_root(&self, generation: Option<u64>) {
        let active_generation = self
            .runtime
            .with(|runtime| runtime.active.as_ref().map(|active| active.root_generation));
        if generation.is_some() && generation == active_generation {
            return;
        }
        if generation.is_none() && active_generation.is_none() {
            let current = self.status.get_untracked();
            let next = match current {
                SettingsStatusKind::RootUnsafe
                | SettingsStatusKind::RootInvalid
                | SettingsStatusKind::RootUnavailable => current,
                _ => SettingsStatusKind::RootInvalid,
            };
            self.set_system();
            self.locale.reset_to_system();
            self.set_locale_status(next, false);
            if next != current {
                self.set_status(next, false);
            }
            return;
        }
        let had_active = active_generation.is_some();
        self.stop_active();
        let Some(generation) = generation else {
            let current = self.status.get_untracked();
            let next = match current {
                SettingsStatusKind::RootUnsafe | SettingsStatusKind::RootInvalid => current,
                _ => SettingsStatusKind::RootInvalid,
            };
            self.set_system();
            self.locale.reset_to_system();
            self.set_status(next, false);
            self.set_locale_status(next, false);
            return;
        };
        let session = self.runtime.with(|runtime| runtime.session);
        let Some(guard) = root_link::acquire(session) else {
            let prior = self.status.get_untracked();
            let kind = if had_active || !matches!(prior, SettingsStatusKind::RootUnavailable) {
                SettingsStatusKind::RootInvalid
            } else {
                SettingsStatusKind::RootUnavailable
            };
            self.set_system();
            self.locale.reset_to_system();
            self.set_status(kind, false);
            self.set_locale_status(kind, false);
            return;
        };
        let epoch = guard.root_epoch();
        self.install_root(Arc::new(guard), epoch, generation);
    }

    fn install_root(
        &self,
        guard: Arc<SettingsConsumerGuard>,
        root_epoch: SettingsRootEpoch,
        root_generation: u64,
    ) {
        let cancel = SettingsCancelFlag::new();
        let ticket = self.runtime.with(|runtime| {
            runtime.active = Some(ActiveRoot {
                guard: Arc::clone(&guard),
                root_epoch,
                root_generation,
                queue: None,
            });
            runtime.ticket = runtime.ticket.wrapping_add(1);
            runtime.cancel = Some(cancel.clone());
            runtime.ticket
        });
        self.set_system();
        self.locale.reset_to_system();
        self.set_status(SettingsStatusKind::Loading, false);
        self.set_locale_status(SettingsStatusKind::Loading, false);
        let ui = *self;
        let read_cancel = cancel.clone();
        let worker = blocking(move || guard.read(&read_cancel));
        self.task_owner.run(move || {
            spawn(async move {
                let outcome = worker.await.unwrap_or(SettingsReadOutcome::Indeterminate);
                ui.finish_load(ticket, root_generation, root_epoch, outcome);
            });
        });
    }

    fn finish_load(
        &self,
        ticket: u64,
        root_generation: u64,
        root_epoch: SettingsRootEpoch,
        outcome: SettingsReadOutcome,
    ) {
        let valid = self.runtime.with(|runtime| {
            runtime.ticket == ticket
                && runtime.active.as_ref().is_some_and(|active| {
                    active.root_generation == root_generation && active.root_epoch == root_epoch
                })
        });
        if !valid {
            return;
        }
        self.clear_operation(ticket);
        match outcome {
            SettingsReadOutcome::Absent => {
                self.runtime.with(|runtime| {
                    if let Some(active) = runtime.active.as_mut() {
                        active.queue = Some(SettingsQueue::new(
                            root_epoch,
                            SettingsConfirmed::new(
                                SettingsDocument::default(),
                                SettingsWriteBaseline::Absent,
                            ),
                        ));
                    }
                });
                self.set_system();
                self.locale.adopt_persisted(LocalePreference::System);
                self.set_status(SettingsStatusKind::Default, false);
                self.set_locale_status(SettingsStatusKind::Default, false);
            }
            SettingsReadOutcome::Present { bytes, baseline } => {
                match SettingsDocument::decode(bytes.as_bytes()) {
                    Ok(document) => {
                        let choice = document.color_scheme();
                        let locale = document.locale();
                        self.runtime.with(|runtime| {
                            if let Some(active) = runtime.active.as_mut() {
                                active.queue = Some(SettingsQueue::new(
                                    root_epoch,
                                    SettingsConfirmed::new(
                                        document,
                                        SettingsWriteBaseline::Existing(baseline),
                                    ),
                                ));
                            }
                        });
                        self.apply_appearance(choice);
                        self.locale.adopt_persisted(locale);
                        self.set_status(SettingsStatusKind::Loaded, false);
                        self.set_locale_status(SettingsStatusKind::Loaded, false);
                    }
                    Err(SettingsDecodeError::UnsupportedSchema) => {
                        self.enter_read_only(SettingsStatusKind::Unsupported, false, false);
                    }
                    Err(_) => self.enter_read_only(SettingsStatusKind::Corrupt, false, false),
                }
            }
            SettingsReadOutcome::Refused(SettingsFileRefusal::StaleRoot) => {
                self.enter_read_only(SettingsStatusKind::RootInvalid, true, false);
            }
            SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeRoot) => {
                self.enter_read_only(SettingsStatusKind::RootUnsafe, false, true);
            }
            SettingsReadOutcome::Refused(SettingsFileRefusal::Unsupported) => {
                self.enter_read_only(SettingsStatusKind::Unsupported, false, false);
            }
            SettingsReadOutcome::Refused(_) | SettingsReadOutcome::Indeterminate => {
                self.enter_read_only(SettingsStatusKind::Unreadable, false, false);
            }
        }
    }

    pub(crate) fn select(&self, choice: ColorSchemeChoice) {
        if !self.status.get_untracked().editable() {
            return;
        }
        self.apply_appearance(choice);
        let step = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let queue = active.queue.as_mut()?;
            queue.select(choice).ok()
        });
        match step {
            Some(SettingsTransition::Start(plan)) => {
                self.set_status(SettingsStatusKind::Saving, false);
                self.start_plan(plan);
            }
            Some(SettingsTransition::Queued) => self.set_status(SettingsStatusKind::Saving, false),
            None => self.set_status(SettingsStatusKind::Failed, false),
        }
    }

    pub(super) fn start_plan(&self, plan: SettingsWritePlan) {
        let setup = self.runtime.with(|runtime| {
            let active = runtime.active.as_ref()?;
            if active.root_epoch != plan.root_epoch {
                return None;
            }
            runtime.ticket = runtime.ticket.wrapping_add(1);
            let cancel = SettingsCancelFlag::new();
            runtime.cancel = Some(cancel.clone());
            Some((Arc::clone(&active.guard), runtime.ticket, cancel))
        });
        let Some((guard, ticket, cancel)) = setup else {
            self.mark_failed(plan.field, false);
            return;
        };
        self.mark_pending(plan.field);
        let ui = *self;
        let request = plan.request.clone();
        let finished_plan = plan.clone();
        let worker = blocking(move || guard.write(request, &cancel));
        self.task_owner.run(move || {
            spawn(async move {
                let outcome = worker.await.unwrap_or(SettingsWriteOutcome::Unknown);
                ui.finish_write(ticket, finished_plan, outcome);
            });
        });
    }

    pub(crate) fn retry(&self) {
        if self.status.get_untracked() == SettingsStatusKind::Failed && self.retry.get_untracked() {
            self.retry_field(SettingsField::ColorScheme);
        }
    }

    pub(super) fn mark_pending(&self, field: SettingsField) {
        match field {
            SettingsField::ColorScheme => self.set_status(SettingsStatusKind::Saving, false),
            SettingsField::Locale => self.set_locale_status(SettingsStatusKind::Saving, false),
        }
    }

    pub(super) fn mark_failed(&self, field: SettingsField, retry: bool) {
        match field {
            SettingsField::ColorScheme => self.set_status(SettingsStatusKind::Failed, retry),
            SettingsField::Locale => self.set_locale_status(SettingsStatusKind::Failed, retry),
        }
    }
}
