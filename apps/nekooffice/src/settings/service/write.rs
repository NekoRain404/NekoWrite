//! Write completion, Unknown reconciliation and Changed baseline refresh.

use super::super::status::read_only_kind;
use super::*;

mod follow;
mod reconcile;
use nekooffice_platform::settings::ColorSchemeChoice;
use nekooffice_platform::settings::{
    SettingsCompletion, SettingsFileBaseline, SettingsFileRefusal,
};

enum ChangedRefresh {
    Start(SettingsWritePlan),
    Queued,
    Failed,
}

pub(super) fn can_retry(queue: &SettingsQueue, field: SettingsField) -> bool {
    queue.can_retry_plan_for(field)
}

impl SettingsUi {
    pub(super) fn finish_write(
        &self,
        ticket: u64,
        plan: SettingsWritePlan,
        outcome: SettingsWriteOutcome,
    ) {
        let valid = self.runtime.with(|runtime| {
            runtime.ticket == ticket
                && runtime
                    .active
                    .as_ref()
                    .is_some_and(|active| active.root_epoch == plan.root_epoch)
        });
        if !valid {
            return;
        }
        self.clear_operation(ticket);
        match outcome {
            SettingsWriteOutcome::Created { baseline }
            | SettingsWriteOutcome::Replaced { baseline } => self.finish_saved(plan, baseline),
            SettingsWriteOutcome::Unknown => self.finish_unknown(plan),
            SettingsWriteOutcome::Refused(SettingsFileRefusal::StaleRoot) => {
                self.enter_read_only(SettingsStatusKind::RootInvalid, true, false);
            }
            SettingsWriteOutcome::Refused(SettingsFileRefusal::UnsafeRoot) => {
                self.enter_read_only(SettingsStatusKind::RootUnsafe, false, true);
            }
            SettingsWriteOutcome::Refused(SettingsFileRefusal::Changed) => {
                self.finish_changed(plan)
            }
            SettingsWriteOutcome::Refused(_) => {
                self.finish_refused(plan.generation, plan.root_epoch, plan.field)
            }
        }
    }

    fn finish_saved(&self, plan: SettingsWritePlan, baseline: SettingsFileBaseline) {
        let completed = self.runtime.with(|runtime| {
            let Some(queue) = runtime
                .active
                .as_mut()
                .and_then(|active| active.queue.as_mut())
            else {
                return false;
            };
            queue.complete_saved(
                plan.generation,
                plan.root_epoch,
                plan.document.clone(),
                baseline,
            ) == SettingsCompletion::Saved
        });
        if completed {
            self.follow_saved(plan.field);
        }
    }

    fn finish_refused(
        &self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        field: SettingsField,
    ) {
        let follow = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let queue = active.queue.as_mut()?;
            if queue.complete_refused(generation, root_epoch) != SettingsCompletion::Failed {
                return None;
            }
            Some((can_retry(queue, field), queue.next_plan()))
        });
        if let Some((retry, next)) = follow {
            self.mark_failed(field, retry);
            if let Some(plan) = next {
                self.start_plan(plan);
            }
        }
    }

    fn finish_changed(&self, plan: SettingsWritePlan) {
        let failed = self.runtime.with(|runtime| {
            let active = runtime.active.as_mut()?;
            let epoch = active.root_epoch;
            let queue = active.queue.as_mut()?;
            Some(
                queue.complete_baseline_changed(plan.generation, epoch)
                    == SettingsCompletion::Failed,
            )
        }) == Some(true);
        if !failed {
            return;
        }
        self.mark_failed(plan.field, false);
        self.spawn_changed_refresh(plan.generation, plan.root_epoch, plan.field);
    }

    fn spawn_changed_refresh(
        &self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        field: SettingsField,
    ) {
        let setup = self.runtime.with(|runtime| {
            let active = runtime.active.as_ref()?;
            runtime.ticket = runtime.ticket.wrapping_add(1);
            let cancel = SettingsCancelFlag::new();
            runtime.cancel = Some(cancel.clone());
            Some((Arc::clone(&active.guard), runtime.ticket, cancel))
        });
        let Some((guard, ticket, cancel)) = setup else {
            return;
        };
        let ui = *self;
        let worker = blocking(move || guard.read(&cancel));
        self.task_owner.run(move || {
            spawn(async move {
                let outcome = worker.await.unwrap_or(SettingsReadOutcome::Indeterminate);
                ui.finish_changed_refresh(ticket, generation, root_epoch, field, outcome);
            });
        });
    }

    fn finish_changed_refresh(
        &self,
        ticket: u64,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        field: SettingsField,
        outcome: SettingsReadOutcome,
    ) {
        if !self.operation_current(ticket) {
            return;
        }
        self.clear_operation(ticket);
        match outcome {
            SettingsReadOutcome::Present { bytes, baseline } => {
                match SettingsDocument::decode(bytes.as_bytes()) {
                    Ok(document) => self.refresh_changed_document(
                        generation,
                        root_epoch,
                        field,
                        document,
                        SettingsWriteBaseline::Existing(baseline),
                    ),
                    Err(SettingsDecodeError::UnsupportedSchema) => {
                        self.enter_read_only(SettingsStatusKind::Unsupported, false, false);
                    }
                    Err(_) => self.enter_read_only(SettingsStatusKind::Corrupt, false, false),
                }
            }
            SettingsReadOutcome::Absent => self.refresh_changed_document(
                generation,
                root_epoch,
                field,
                SettingsDocument::default(),
                SettingsWriteBaseline::Absent,
            ),
            other => {
                if let Some((kind, stale, unsafe_root)) = read_only_kind(other) {
                    self.enter_read_only(kind, stale, unsafe_root);
                }
            }
        }
    }

    fn refresh_changed_document(
        &self,
        generation: SettingsGeneration,
        root_epoch: SettingsRootEpoch,
        field: SettingsField,
        document: SettingsDocument,
        baseline: SettingsWriteBaseline,
    ) {
        let confirmed_locale = document.locale();
        let confirmed_theme = document.theme_id();
        let confirmed_color = document.color_scheme();
        let confirmed_fonts = document.font_fields();
        let status_baseline = baseline.clone();
        let kind = if matches!(status_baseline, SettingsWriteBaseline::Absent) {
            SettingsStatusKind::Default
        } else {
            SettingsStatusKind::Loaded
        };
        let next = self.runtime.with(move |runtime| {
            let active = runtime.active.as_mut()?;
            let queue = active.queue.as_mut()?;
            match queue.refresh_after_changed(generation, root_epoch, document, baseline) {
                Ok(SettingsTransition::Start(plan)) => Some(ChangedRefresh::Start(plan)),
                Ok(SettingsTransition::Queued) => Some(ChangedRefresh::Queued),
                Err(_) => Some(ChangedRefresh::Failed),
            }
        });
        match next {
            Some(ChangedRefresh::Start(plan)) => {
                self.adopt_refreshed_locale_if_uncontested(confirmed_locale);
                self.apply_refreshed_appearance_if_uncontested(confirmed_theme, confirmed_color);
                self.apply_refreshed_fonts_if_uncontested(confirmed_fonts);
                self.sync_refreshed_field_status(field, kind);
                self.start_plan(plan);
            }
            Some(ChangedRefresh::Queued) => {
                self.adopt_refreshed_locale_if_uncontested(confirmed_locale);
                self.apply_refreshed_appearance_if_uncontested(confirmed_theme, confirmed_color);
                self.apply_refreshed_fonts_if_uncontested(confirmed_fonts);
                self.sync_refreshed_field_status(field, kind);
            }
            Some(ChangedRefresh::Failed) => self.mark_failed(field, false),
            None => {}
        }
    }

    fn refreshed_field_uncontested(&self, field: SettingsField) -> bool {
        self.runtime.with(|runtime| {
            let Some(queue) = runtime
                .active
                .as_ref()
                .and_then(|active| active.queue.as_ref())
            else {
                return false;
            };
            queue
                .pending_value(field)
                .is_none_or(|value| value.matches(&queue.confirmed().document))
        })
    }

    fn apply_refreshed_fonts_if_uncontested(&self, fields: nekooffice_fonts::PreferenceFields) {
        let uncontested = nekooffice_fonts::FontField::ALL
            .iter()
            .all(|field| self.refreshed_field_uncontested(font_settings_field(*field)));
        if uncontested {
            self.font.adopt_fields(fields);
        }
    }

    fn adopt_refreshed_locale_if_uncontested(
        &self,
        confirmed_locale: nekooffice_localization::LocalePreference,
    ) {
        if self.refreshed_field_uncontested(SettingsField::Locale) {
            self.locale.adopt_persisted(confirmed_locale);
        }
    }

    /// Re-reads adopt external changes only for appearance subfields without
    /// a local pending intent; the other subfield keeps its requested value.
    fn apply_refreshed_appearance_if_uncontested(
        &self,
        theme_id: nekooffice_appearance::ThemeId,
        color_scheme: ColorSchemeChoice,
    ) {
        let adopt_theme = self.refreshed_field_uncontested(SettingsField::ThemeId);
        let adopt_color = self.refreshed_field_uncontested(SettingsField::ColorScheme);
        if adopt_theme || adopt_color {
            let _ = self.appearance.adopt_persisted_fields(
                adopt_theme.then_some(theme_id),
                adopt_color.then_some(color_scheme),
            );
        }
    }

    fn sync_refreshed_field_status(&self, field: SettingsField, kind: SettingsStatusKind) {
        let pending = self.runtime.with(|runtime| {
            runtime
                .active
                .as_ref()
                .and_then(|active| active.queue.as_ref())
                .is_some_and(|queue| {
                    queue
                        .pending_value(field)
                        .is_some_and(|value| !value.matches(&queue.confirmed().document))
                })
        });
        if pending {
            self.mark_pending(field);
        } else {
            match field {
                SettingsField::ColorScheme | SettingsField::ThemeId => self.set_status(kind, false),
                SettingsField::Locale => self.set_locale_status(kind, false),
                SettingsField::FontSource
                | SettingsField::CjkFontFamily
                | SettingsField::UiFont
                | SettingsField::SourceFont
                | SettingsField::EditorViewFont => self.set_font_status(kind, false),
            }
        }
    }
}

fn font_settings_field(field: nekooffice_fonts::FontField) -> SettingsField {
    match field {
        nekooffice_fonts::FontField::Source => SettingsField::FontSource,
        nekooffice_fonts::FontField::CjkFamily => SettingsField::CjkFontFamily,
        nekooffice_fonts::FontField::Ui => SettingsField::UiFont,
        nekooffice_fonts::FontField::SourceView => SettingsField::SourceFont,
        nekooffice_fonts::FontField::EditorView => SettingsField::EditorViewFont,
    }
}
