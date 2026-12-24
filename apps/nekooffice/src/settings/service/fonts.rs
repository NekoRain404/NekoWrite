//! Font selection actions. Runtime preview state changes first; the validated
//! top-level font field is then appended to the shared single-writer queue.

use nekooffice_fonts::{FontFamilyName, FontField, FontFieldUpdate, FontFieldValue, FontSource};
use nekooffice_platform::settings::{SettingsField, SettingsTransition, SettingsValue};

use super::{SettingsStatusKind, SettingsUi};
use crate::fonts::FontService;

impl SettingsUi {
    pub(crate) fn font(&self) -> FontService {
        self.font
    }

    pub(crate) fn select_font_source(&self, source: FontSource) {
        self.select_font_field(FontField::Source, FontFieldValue::Source(source));
    }

    pub(crate) fn select_cjk_font(&self, family: Option<FontFamilyName>) {
        self.select_font_field(FontField::CjkFamily, FontFieldValue::Family(family));
    }

    pub(crate) fn select_role_font(&self, field: FontField, family: Option<FontFamilyName>) {
        self.select_font_field(field, FontFieldValue::Family(family));
    }

    fn select_font_field(&self, field: FontField, value: FontFieldValue) {
        if !self.status.get_untracked().editable() {
            return;
        }
        let Ok(update) = FontFieldUpdate::new(field, value) else {
            self.set_font_status(SettingsStatusKind::Failed, false);
            return;
        };
        if !self
            .font
            .select_field(update.field(), update.value().clone())
        {
            self.set_font_status(SettingsStatusKind::Failed, false);
            return;
        }
        let step = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let queue = active.queue.as_mut()?;
            queue.select_value(SettingsValue::Font(update)).ok()
        });
        match step {
            Some(SettingsTransition::Start(plan)) => {
                self.set_font_status(SettingsStatusKind::Saving, false);
                self.start_plan(plan);
            }
            Some(SettingsTransition::Queued) => {
                self.set_font_status(SettingsStatusKind::Saving, false);
            }
            None => self.set_font_status(SettingsStatusKind::Failed, false),
        }
    }

    pub(crate) fn refresh_fonts(&self) {
        self.font.refresh_system();
    }

    pub(crate) fn retry_fonts(&self) {
        self.retry_field(SettingsField::FontSource);
    }
}

fn _field_marker(_: FontField) -> SettingsField {
    SettingsField::FontSource
}
