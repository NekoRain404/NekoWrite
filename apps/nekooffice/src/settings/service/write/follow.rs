//! Post-save field settlement and status comparison, split from write.rs to
//! keep orchestration files below the line budget.

use super::*;

enum SavedFollow {
    Start {
        plan: SettingsWritePlan,
        saved_ready: bool,
    },
    Settle {
        field: SettingsField,
        other_failed: Option<SettingsField>,
    },
    Inconsistent(SettingsField),
    Stale,
}

impl SettingsUi {
    pub(super) fn follow_saved(&self, saved_field: SettingsField) {
        let follow: SavedFollow = self.runtime.with(|runtime| {
            let Some(queue) = runtime
                .active
                .as_mut()
                .and_then(|active| active.queue.as_mut())
            else {
                return SavedFollow::Stale;
            };
            let document = queue.confirmed().document.clone();
            let pending = |field| {
                queue
                    .pending_value(field)
                    .is_some_and(|value| !value.matches(&document))
            };
            let other_group: &[SettingsField] = if saved_field.fonts() {
                &[
                    SettingsField::ColorScheme,
                    SettingsField::ThemeId,
                    SettingsField::Locale,
                ]
            } else if saved_field.appearance() {
                &[
                    SettingsField::Locale,
                    SettingsField::FontSource,
                    SettingsField::CjkFontFamily,
                    SettingsField::UiFont,
                    SettingsField::SourceFont,
                    SettingsField::EditorViewFont,
                ]
            } else {
                &[
                    SettingsField::ColorScheme,
                    SettingsField::ThemeId,
                    SettingsField::FontSource,
                    SettingsField::CjkFontFamily,
                    SettingsField::UiFont,
                    SettingsField::SourceFont,
                    SettingsField::EditorViewFont,
                ]
            };
            let saved_pending = saved_field.group().iter().any(|field| pending(*field));
            let saved_ready = !saved_pending;
            let other_failed = other_group
                .iter()
                .find(|field| pending(**field) && queue.failed_generation_for(**field).is_none())
                .copied();
            if let Some(next) = queue.next_plan() {
                return SavedFollow::Start {
                    plan: next,
                    saved_ready,
                };
            }
            if saved_pending {
                return SavedFollow::Inconsistent(saved_field);
            }
            SavedFollow::Settle {
                field: saved_field,
                other_failed,
            }
        });
        match follow {
            SavedFollow::Start { plan, saved_ready } => {
                if saved_ready {
                    self.mark_saved_field(saved_field);
                }
                self.start_plan(plan);
            }
            SavedFollow::Settle {
                field,
                other_failed,
            } => {
                if let Some(failed) = other_failed {
                    self.mark_failed(failed, false);
                }
                self.mark_saved_field(field);
            }
            SavedFollow::Inconsistent(field) => {
                let retry = self.runtime.with(|runtime| {
                    runtime
                        .active
                        .as_ref()
                        .and_then(|active| active.queue.as_ref())
                        .is_some_and(|queue| queue.can_retry_plan_for(field))
                });
                self.mark_failed(field, retry);
            }
            SavedFollow::Stale => {}
        }
    }

    fn mark_saved_field(&self, field: SettingsField) {
        match field {
            SettingsField::ColorScheme | SettingsField::ThemeId => {
                let confirmed = self.runtime.with(|runtime| {
                    runtime
                        .active
                        .as_ref()
                        .and_then(|active| active.queue.as_ref())
                        .map(|queue| queue.confirmed().document.appearance())
                });
                if confirmed == Some(self.appearance.preference()) {
                    self.set_status(SettingsStatusKind::Saved, false);
                } else {
                    self.set_status(SettingsStatusKind::Failed, false);
                }
            }
            SettingsField::Locale => {
                let confirmed = self.runtime.with(|runtime| {
                    runtime
                        .active
                        .as_ref()
                        .and_then(|active| active.queue.as_ref())
                        .map(|queue| queue.confirmed().document.locale())
                });
                if confirmed == Some(self.locale.preference()) {
                    self.set_locale_status(SettingsStatusKind::Saved, false);
                } else {
                    self.set_locale_status(SettingsStatusKind::Failed, false);
                }
            }
            SettingsField::FontSource
            | SettingsField::CjkFontFamily
            | SettingsField::UiFont
            | SettingsField::SourceFont
            | SettingsField::EditorViewFont => {
                let confirmed = self.runtime.with(|runtime| {
                    runtime
                        .active
                        .as_ref()
                        .and_then(|active| active.queue.as_ref())
                        .map(|queue| queue.confirmed().document.font_fields())
                });
                if confirmed.is_some_and(|fields| {
                    fields.source == self.font.fields().source
                        && fields.cjk_family == self.font.fields().cjk_family
                        && fields.ui == self.font.fields().ui
                        && fields.source_view == self.font.fields().source_view
                        && fields.editor_view == self.font.fields().editor_view
                }) {
                    self.set_font_status(SettingsStatusKind::Saved, false);
                } else {
                    self.set_font_status(SettingsStatusKind::Failed, false);
                }
            }
        }
    }
}
