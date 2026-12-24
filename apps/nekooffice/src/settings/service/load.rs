//! Settings root read completion, split from the queue orchestration root.

use super::*;

impl SettingsUi {
    pub(super) fn finish_load(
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
                self.reset_appearance_default();
                self.locale.adopt_persisted(LocalePreference::System);
                self.font.adopt_fields(Default::default());
                self.set_status(SettingsStatusKind::Default, false);
                self.set_locale_status(SettingsStatusKind::Default, false);
                self.set_font_status(SettingsStatusKind::Default, false);
            }
            SettingsReadOutcome::Present { bytes, baseline } => {
                match SettingsDocument::decode(bytes.as_bytes()) {
                    Ok(document) => {
                        let preference = document.appearance();
                        let locale = document.locale();
                        let font_fields = document.font_fields();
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
                        self.adopt_appearance(preference);
                        self.locale.adopt_persisted(locale);
                        self.font.adopt_fields(font_fields);
                        self.set_status(SettingsStatusKind::Loaded, false);
                        self.set_locale_status(SettingsStatusKind::Loaded, false);
                        self.set_font_status(SettingsStatusKind::Loaded, false);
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
}
