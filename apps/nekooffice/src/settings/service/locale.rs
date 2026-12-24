//! Locale selection actions: validate and publish the runtime preference
//! first, then enqueue persistence through the shared single-writer queue.

use nekooffice_localization::LocalePreference;
use nekooffice_platform::settings::{SettingsField, SettingsTransition};

use super::SettingsStatusKind;
use super::SettingsUi;
use crate::localization::LocaleService;

impl SettingsUi {
    pub(crate) fn locale(&self) -> LocaleService {
        self.locale
    }

    pub(crate) fn refresh_language(&self) {
        self.locale.refresh_manual();
    }

    pub(crate) fn select_locale(&self, preference: LocalePreference) {
        if !self.status.get_untracked().editable() {
            return;
        }
        if !self.locale.select_manual(preference.clone()) {
            self.set_locale_status(SettingsStatusKind::Failed, false);
            return;
        }
        let step = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let queue = active.queue.as_mut()?;
            queue.select_locale(preference).ok()
        });
        match step {
            Some(SettingsTransition::Start(plan)) => {
                self.set_locale_status(SettingsStatusKind::Saving, false);
                self.start_plan(plan);
            }
            Some(SettingsTransition::Queued) => {
                self.set_locale_status(SettingsStatusKind::Saving, false);
            }
            None => self.set_locale_status(SettingsStatusKind::Failed, false),
        }
    }

    pub(crate) fn retry_locale(&self) {
        self.retry_field(SettingsField::Locale);
    }

    pub(super) fn retry_field(&self, field: SettingsField) {
        let step = self.runtime.with(|runtime| {
            let queue = runtime.active.as_mut()?.queue.as_mut()?;
            queue.retry_plan_for(field)
        });
        if let Some(plan) = step {
            if field == SettingsField::Locale {
                self.set_locale_status(SettingsStatusKind::Saving, false);
            } else {
                self.set_status(SettingsStatusKind::Saving, false);
            }
            self.start_plan(plan);
        } else {
            match field {
                SettingsField::ColorScheme => self.retry.set(false),
                SettingsField::Locale => self.locale_retry.set(false),
            }
        }
    }
}
