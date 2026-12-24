//! Appearance/color selection actions. The runtime snapshot changes first,
//! then the full appearance preference is merged into the single write queue.

use nekooffice_appearance::{AppearancePreference, ColorSchemeChoice, ThemeId};
use nekooffice_platform::settings::{SettingsField, SettingsTransition};

use super::{SettingsStatusKind, SettingsUi};

impl SettingsUi {
    pub(super) fn adopt_appearance(&self, preference: AppearancePreference) {
        if self.appearance.adopt_persisted(preference).is_err() {
            self.set_status(SettingsStatusKind::Failed, false);
        }
    }

    pub(crate) fn select(&self, choice: ColorSchemeChoice) {
        if !self.status.get_untracked().editable() {
            return;
        }
        if self.appearance.select_color(choice).is_err() {
            self.set_status(SettingsStatusKind::Failed, false);
            return;
        }
        self.persist_current_appearance();
    }

    pub(crate) fn select_theme(&self, theme_id: ThemeId) {
        if !self.status.get_untracked().editable() {
            return;
        }
        if self.appearance.select_theme(theme_id).is_err() {
            self.set_status(SettingsStatusKind::Failed, false);
            return;
        }
        self.persist_current_appearance();
    }

    pub(crate) fn select_builtin_theme(&self) {
        self.select_theme(ThemeId::builtin());
    }

    fn persist_current_appearance(&self) {
        let preference = self.appearance.preference();
        let step = self.runtime.with(|runtime| {
            let queue = runtime.active.as_mut()?.queue.as_mut()?;
            let step = queue.select_appearance(preference).ok();
            Some((step, queue.has_pending()))
        });
        match step {
            Some((Some(SettingsTransition::Start(plan)), _)) => {
                self.set_status(SettingsStatusKind::Saving, false);
                self.start_plan(plan);
            }
            Some((Some(SettingsTransition::Queued), true)) => {
                self.set_status(SettingsStatusKind::Saving, false);
            }
            Some((Some(SettingsTransition::Queued), false)) => {}
            Some((None, _)) | None => self.set_status(SettingsStatusKind::Failed, false),
        }
    }

    pub(crate) fn retry(&self) {
        if self.status.get_untracked() == SettingsStatusKind::Failed && self.retry.get_untracked() {
            self.retry_field(SettingsField::ColorScheme);
        }
    }

    pub(super) fn retry_field(&self, field: SettingsField) {
        let step = self.runtime.with(|runtime| {
            let queue = runtime.active.as_mut()?.queue.as_mut()?;
            queue.retry_plan_for(field)
        });
        if let Some(plan) = step {
            self.mark_pending(plan.field);
            self.start_plan(plan);
        } else {
            match field {
                SettingsField::ColorScheme | SettingsField::ThemeId => self.retry.set(false),
                SettingsField::Locale => self.locale_retry.set(false),
                SettingsField::FontSource
                | SettingsField::CjkFontFamily
                | SettingsField::UiFont
                | SettingsField::SourceFont
                | SettingsField::EditorViewFont => self.font_retry.set(false),
            }
        }
    }
}
