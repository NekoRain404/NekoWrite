//! Settings service root lifecycle and pure queue orchestration. The guarded
//! platform port is only held behind RootSession's consumer lease; write and
//! reconciliation completion live in the private `write` submodule.

use std::rc::Rc;
use std::sync::Arc;

use nekooffice_localization::LocalePreference;
use nekooffice_platform::settings::{
    SettingsCancelFlag, SettingsConfirmed, SettingsDecodeError, SettingsDocument, SettingsField,
    SettingsFileRefusal, SettingsGeneration, SettingsQueue, SettingsReadOutcome, SettingsRootEpoch,
    SettingsTransition, SettingsWriteBaseline, SettingsWriteOutcome, SettingsWritePlan,
};
use nsh_core::element::{blocking, spawn};
use nsh_core::prelude::*;

use super::root_link;
use super::status::SettingsStatusKind;
use crate::appearance::AppearanceService;
use crate::fonts::FontService;
use crate::localization::LocaleService;
use crate::route::HOME_ROUTE_ID;
use crate::startup_migration::root_session::{RootSession, SettingsConsumerGuard};

mod fonts;
mod load;
mod locale;
mod select;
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
    pub(crate) retry: Signal<bool>,
    pub(crate) locale_status: Signal<SettingsStatusKind>,
    pub(crate) locale_retry: Signal<bool>,
    pub(crate) font_status: Signal<SettingsStatusKind>,
    pub(crate) font_retry: Signal<bool>,
    appearance: AppearanceService,
    locale: LocaleService,
    font: FontService,
    pub(crate) panel_visible: Signal<bool>,
    pub(crate) panel_open: Signal<bool>,
    pub(crate) current_route: Signal<&'static str>,
    pub(crate) settings_open_ref: ElementRef,
    focus_guard: Stored<Rc<dyn Fn() -> bool>>,
    focus_generation: Stored<u64>,
    runtime: Stored<Runtime>,
    task_owner: Owner,
}

impl SettingsUi {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        session: Stored<RootSession>,
        panel_open: Signal<bool>,
        current_route: Signal<&'static str>,
        on_stale: Rc<dyn Fn()>,
        on_unsafe: Rc<dyn Fn()>,
        focus_guard: Rc<dyn Fn() -> bool>,
        appearance: AppearanceService,
        locale: LocaleService,
        font: FontService,
    ) -> Self {
        Self {
            status: signal(SettingsStatusKind::RootUnavailable),
            retry: signal(false),
            locale_status: signal(SettingsStatusKind::RootUnavailable),
            locale_retry: signal(false),
            font_status: signal(SettingsStatusKind::RootUnavailable),
            font_retry: signal(false),
            appearance,
            locale,
            font,
            panel_visible: signal(false),
            panel_open,
            current_route,
            settings_open_ref: element_ref(),
            focus_guard: stored(focus_guard),
            focus_generation: stored(0u64),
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
        self.advance_focus_generation();
        self.panel_visible.set(true);
        self.panel_open.set(true);
        self.current_route.set(HOME_ROUTE_ID);
    }

    pub(crate) fn close_panel(&self) {
        let generation = self.advance_focus_generation();
        self.panel_visible.set(false);
        self.panel_open.set(false);
        self.current_route.set(HOME_ROUTE_ID);
        let ui = *self;
        nsh_core::element::after_render(move || {
            let current = ui.focus_generation.with(|current| *current);
            let panel_visible = ui.panel_visible.get_untracked();
            let panel_open = ui.panel_open.get_untracked();
            let guard = ui.focus_guard.with(|guard| guard());
            let node_present = ui.settings_open_ref.node().is_some();
            if focus_return_is_current(
                generation,
                current,
                panel_visible,
                panel_open,
                guard,
                node_present,
            ) {
                ui.settings_open_ref.focus();
            }
        });
    }

    pub(crate) fn hide_panel(&self) {
        self.advance_focus_generation();
        self.panel_visible.set(false);
    }

    fn advance_focus_generation(&self) -> u64 {
        self.focus_generation.with(|generation| {
            *generation = generation.wrapping_add(1);
            *generation
        })
    }

    pub(super) fn set_status(&self, kind: SettingsStatusKind, retry: bool) {
        self.status.set(kind);
        self.retry.set(retry);
    }

    pub(super) fn set_locale_status(&self, kind: SettingsStatusKind, retry: bool) {
        self.locale_status.set(kind);
        self.locale_retry.set(retry);
    }

    pub(super) fn set_font_status(&self, kind: SettingsStatusKind, retry: bool) {
        self.font_status.set(kind);
        self.font_retry.set(retry);
    }

    pub(crate) fn appearance(&self) -> AppearanceService {
        self.appearance
    }

    pub(super) fn reset_appearance_default(&self) {
        let _ = self.appearance.reset_to_default();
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
        self.reset_appearance_default();
        self.locale.reset_to_system();
        self.font.reset_to_default();
        self.set_status(kind, false);
        self.set_locale_status(kind, false);
        self.set_font_status(kind, false);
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
            self.reset_appearance_default();
            self.locale.reset_to_system();
            self.font.reset_to_default();
            self.set_locale_status(next, false);
            self.set_font_status(next, false);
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
            self.reset_appearance_default();
            self.locale.reset_to_system();
            self.font.reset_to_default();
            self.set_status(next, false);
            self.set_locale_status(next, false);
            self.set_font_status(next, false);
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
            self.reset_appearance_default();
            self.locale.reset_to_system();
            self.font.reset_to_default();
            self.set_status(kind, false);
            self.set_locale_status(kind, false);
            self.set_font_status(kind, false);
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
        self.reset_appearance_default();
        self.locale.reset_to_system();
        self.font.reset_to_default();
        self.set_status(SettingsStatusKind::Loading, false);
        self.set_locale_status(SettingsStatusKind::Loading, false);
        self.set_font_status(SettingsStatusKind::Loading, false);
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

    pub(super) fn mark_pending(&self, field: SettingsField) {
        match field {
            SettingsField::ColorScheme | SettingsField::ThemeId => {
                self.set_status(SettingsStatusKind::Saving, false)
            }
            SettingsField::Locale => self.set_locale_status(SettingsStatusKind::Saving, false),
            SettingsField::FontSource
            | SettingsField::CjkFontFamily
            | SettingsField::UiFont
            | SettingsField::SourceFont
            | SettingsField::EditorViewFont => {
                self.set_font_status(SettingsStatusKind::Saving, false)
            }
        }
    }

    pub(super) fn mark_failed(&self, field: SettingsField, retry: bool) {
        match field {
            SettingsField::ColorScheme | SettingsField::ThemeId => {
                self.set_status(SettingsStatusKind::Failed, retry)
            }
            SettingsField::Locale => self.set_locale_status(SettingsStatusKind::Failed, retry),
            SettingsField::FontSource
            | SettingsField::CjkFontFamily
            | SettingsField::UiFont
            | SettingsField::SourceFont
            | SettingsField::EditorViewFont => {
                self.set_font_status(SettingsStatusKind::Failed, retry)
            }
        }
    }
}

/// The deferred focus return belongs only to the close that scheduled it.
/// Reopening the panel, another layer taking the content slot, or replacing
/// the opener node must all leave focus where the newer owner put it.
fn focus_return_is_current(
    expected_generation: u64,
    current_generation: u64,
    panel_visible: bool,
    panel_open: bool,
    focus_allowed: bool,
    node_present: bool,
) -> bool {
    expected_generation == current_generation
        && !panel_visible
        && !panel_open
        && focus_allowed
        && node_present
}

#[cfg(test)]
mod tests {
    use super::focus_return_is_current;

    #[test]
    fn stale_close_generation_cannot_steal_focus_after_reopen() {
        // open_panel advances the generation before the deferred callback runs.
        assert!(!focus_return_is_current(1, 2, false, false, true, true));
        // Even with a fresh generation, an open panel or another owner refuses.
        assert!(!focus_return_is_current(2, 2, true, true, true, true));
        assert!(!focus_return_is_current(2, 2, false, false, false, true));
        assert!(!focus_return_is_current(2, 2, false, false, true, false));
        assert!(focus_return_is_current(2, 2, false, false, true, true));
    }
}
