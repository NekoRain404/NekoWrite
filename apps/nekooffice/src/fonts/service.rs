//! Runtime font catalog/snapshot service. Only an explicit System choice (or a
//! persisted System source) scans; previews are static and never touch views.

use std::sync::Arc;

use nekooffice_fonts::FontCatalogPort;
use nekooffice_fonts::{
    BundledCatalogState, CancelFlag, CatalogFailure, CatalogOutcome, FamilyVerification,
    FontFamilyName, FontField, FontFieldValue, FontPreference, FontPreferenceState,
    FontResolverInputs, FontRole, FontSnapshot, FontSource, PreferenceFields, ScanState,
    SystemCatalogRequest, SystemResolutionState, VerificationState, WireValue, decode_preference,
};
use nsh_core::element::{blocking, spawn};
use nsh_core::prelude::*;

mod catalog;

use catalog::{SourceAction, cancel_pair};

struct Runtime {
    port: Arc<dyn FontCatalogPort>,
    fields: PreferenceFields,
    preference_state: FontPreferenceState,
    preference: FontPreference,
    locale: String,
    bundled: BundledCatalogState,
    system: SystemResolutionState,
    snapshot: FontSnapshot,
    scan_ticket: u64,
    scan_cancel: Option<CancelFlag>,
    verify_ticket: u64,
    verify_cancel: Option<CancelFlag>,
    disposed: bool,
}

#[derive(Clone, Copy)]
pub struct FontService {
    snapshot: Signal<FontSnapshot>,
    runtime: Stored<Runtime>,
    owner: Owner,
}

impl FontService {
    pub fn new(port: Arc<dyn FontCatalogPort>, locale: String) -> Self {
        Self::with_bundled(port, locale, BundledCatalogState::NotPackaged)
    }

    pub fn with_bundled(
        port: Arc<dyn FontCatalogPort>,
        locale: String,
        bundled: BundledCatalogState,
    ) -> Self {
        let fields = PreferenceFields::default();
        let (preference_state, preference) = decode_preference(&fields);
        let system = SystemResolutionState::default();
        let base = FontSnapshot::assemble(
            Default::default(),
            Default::default(),
            &FontResolverInputs {
                preference: &preference,
                preference_state,
                locale: &locale,
                bundled: &bundled,
                system: &system,
                previous: None,
            },
        );
        Self {
            snapshot: signal(base.clone()),
            runtime: stored(Runtime {
                port,
                fields,
                preference_state,
                preference,
                locale,
                bundled,
                system,
                snapshot: base,
                scan_ticket: 0,
                scan_cancel: None,
                verify_ticket: 0,
                verify_cancel: None,
                disposed: false,
            }),
            owner: Owner::current(),
        }
    }

    pub fn snapshot_signal(&self) -> Signal<FontSnapshot> {
        self.snapshot
    }

    pub fn snapshot(&self) -> FontSnapshot {
        self.snapshot.get_untracked()
    }

    pub fn fields(&self) -> PreferenceFields {
        self.runtime.with(|runtime| runtime.fields.clone())
    }

    pub fn preference(&self) -> FontPreference {
        self.runtime.with(|runtime| runtime.preference.clone())
    }

    pub fn preference_state(&self) -> FontPreferenceState {
        self.runtime.with(|runtime| runtime.preference_state)
    }

    /// Adopt the persisted/confirmed top-level fields. Only a persisted System
    /// source starts a scan; Bundled never enumerates system fonts.
    pub fn adopt_fields(&self, fields: PreferenceFields) {
        let (state, preference) = decode_preference(&fields);
        self.runtime.with(|runtime| {
            runtime.fields = fields;
            runtime.preference_state = state;
            runtime.preference = preference;
        });
        self.apply_source_policy();
    }

    pub fn set_locale(&self, locale: String) {
        let changed = self.runtime.with(|runtime| {
            if runtime.locale == locale {
                false
            } else {
                runtime.locale = locale;
                true
            }
        });
        if changed {
            self.publish();
        }
    }

    /// Update one top-level field for the current session. Returns false for a
    /// future source (read-only), where no field may be overwritten.
    pub fn select_field(&self, field: FontField, value: FontFieldValue) -> bool {
        // Validate before touching raw fields: a mismatched pair is a caller
        // bug and must not become invalid text in settings or a snapshot.
        if !value.accepts(field) {
            return false;
        }
        let allowed = self.runtime.with(|runtime| {
            if runtime.disposed || runtime.preference_state == FontPreferenceState::FutureSource {
                return false;
            }
            let raw = match &value {
                FontFieldValue::Source(source) => WireValue::Text(source.as_str().to_owned()),
                FontFieldValue::Family(Some(family)) => WireValue::Text(family.as_str().to_owned()),
                FontFieldValue::Family(None) => WireValue::Null,
            };
            set_wire(&mut runtime.fields, field, raw);
            let (state, preference) = decode_preference(&runtime.fields);
            runtime.preference_state = state;
            runtime.preference = preference;
            true
        });
        if !allowed {
            return false;
        }
        self.apply_source_policy();
        true
    }

    pub fn reset_to_default(&self) {
        let fields = PreferenceFields::default();
        let (state, preference) = decode_preference(&fields);
        let cancels = self.runtime.with(|runtime| {
            runtime.fields = fields;
            runtime.preference_state = state;
            runtime.preference = preference;
            runtime.scan_ticket = runtime.scan_ticket.wrapping_add(1);
            runtime.verify_ticket = runtime.verify_ticket.wrapping_add(1);
            runtime.system = SystemResolutionState::default();
            (runtime.scan_cancel.take(), runtime.verify_cancel.take())
        });
        cancel_pair(cancels);
        self.publish();
    }

    /// Foreground/Refresh action. It is a no-op for the Bundled source.
    pub fn refresh_system(&self) {
        let system_source = self
            .runtime
            .with(|runtime| runtime.preference.source == FontSource::System && !runtime.disposed);
        if system_source {
            self.trigger_scan();
        }
    }

    pub fn dispose(&self) {
        let cancels = self.runtime.with(|runtime| {
            if runtime.disposed {
                return (None, None);
            }
            runtime.disposed = true;
            runtime.scan_ticket = runtime.scan_ticket.wrapping_add(1);
            runtime.verify_ticket = runtime.verify_ticket.wrapping_add(1);
            (runtime.scan_cancel.take(), runtime.verify_cancel.take())
        });
        cancel_pair(cancels);
    }

    fn apply_source_policy(&self) {
        let action = self.runtime.with(|runtime| {
            if runtime.disposed {
                return SourceAction::Publish;
            }
            match runtime.preference.source {
                FontSource::Bundled => {
                    runtime.scan_ticket = runtime.scan_ticket.wrapping_add(1);
                    runtime.verify_ticket = runtime.verify_ticket.wrapping_add(1);
                    let cancels = (runtime.scan_cancel.take(), runtime.verify_cancel.take());
                    runtime.system = SystemResolutionState::default();
                    SourceAction::Bundled(cancels)
                }
                FontSource::System => match runtime.system.scan {
                    ScanState::Loaded => SourceAction::Verify,
                    ScanState::Loading => SourceAction::Publish,
                    _ => SourceAction::Scan,
                },
            }
        });
        match action {
            SourceAction::Bundled(cancels) => {
                cancel_pair(cancels);
                self.publish();
            }
            SourceAction::Scan => self.trigger_scan(),
            SourceAction::Verify => {
                self.publish();
                self.start_verify();
            }
            SourceAction::Publish => self.publish(),
        }
    }

    fn publish(&self) {
        let next = self.runtime.with(|runtime| {
            let current = &runtime.snapshot;
            let diagnostics = current
                .diagnostics_revision
                .next()
                .unwrap_or(current.diagnostics_revision);
            let candidate = FontSnapshot::assemble(
                current.generation,
                diagnostics,
                &FontResolverInputs {
                    preference: &runtime.preference,
                    preference_state: runtime.preference_state,
                    locale: &runtime.locale,
                    bundled: &runtime.bundled,
                    system: &runtime.system,
                    previous: Some(current),
                },
            );
            let generation = if current.effective_eq(&candidate) {
                current.generation
            } else {
                current.generation.next().unwrap_or(current.generation)
            };
            candidate.with_identity(generation, diagnostics)
        });
        self.runtime.with(|runtime| runtime.snapshot = next.clone());
        self.snapshot.set(next);
    }
}

fn set_wire(fields: &mut PreferenceFields, field: FontField, raw: WireValue) {
    match field {
        FontField::Source => fields.source = raw,
        FontField::CjkFamily => fields.cjk_family = raw,
        FontField::Ui => fields.ui = raw,
        FontField::SourceView => fields.source_view = raw,
        FontField::EditorView => fields.editor_view = raw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::Root;
    use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
    use nsh_testing::Headless;

    struct UnusedPort;

    impl FontCatalogPort for UnusedPort {
        fn scan(&self, _request: &SystemCatalogRequest, _cancel: &CancelFlag) -> CatalogOutcome {
            CatalogOutcome::Failed(CatalogFailure::Io)
        }

        fn verify_family(
            &self,
            _source: FontSource,
            _family: &FontFamilyName,
            _cancel: &CancelFlag,
        ) -> FamilyVerification {
            FamilyVerification::Unavailable
        }
    }

    #[component]
    fn FontServiceMismatchProbe() -> impl IntoElement {
        let service = FontService::new(Arc::new(UnusedPort), "en".to_owned());
        let fields = service.fields();
        let state = service.preference_state();
        let preference = service.preference();
        let snapshot = service.snapshot();
        let ui_with_source =
            service.select_field(FontField::Ui, FontFieldValue::Source(FontSource::System));
        let source_with_family = service.select_field(
            FontField::Source,
            FontFieldValue::Family(Some(FontFamilyName::parse("Wrong").unwrap())),
        );
        let unchanged = service.fields() == fields
            && service.preference_state() == state
            && service.preference() == preference
            && service.snapshot() == snapshot;
        let summary = format!("{ui_with_source}|{source_with_family}|{unchanged}");
        nsh_core::element::desktop::window()
            .id("font-service-mismatch-probe")
            .content(move || text(summary.clone()).test_id("font-service-mismatch-probe"))
    }

    #[test]
    fn mismatched_field_value_returns_false_and_leaves_state_untouched() -> Result<(), String> {
        let config = EngineConfig {
            viewport: Size::new(Points(400.0), Points(200.0)),
            environment: Environment {
                os: Os::Linux,
                idiom: Idiom::Desktop,
                color_scheme: ColorScheme::Light,
                ..Environment::default()
            },
            ..EngineConfig::new(Root::of::<FontServiceMismatchProbe>())
        };
        let mut app = Headless::start(config).map_err(|error| error.to_string())?;
        app.wait_for("id:font-service-mismatch-probe")?;
        let node = app
            .screen()
            .accessibility(Some("id:font-service-mismatch-probe"))?
            .expect("probe node");
        assert_eq!(node.name, "false|false|true");
        Ok(())
    }
}
