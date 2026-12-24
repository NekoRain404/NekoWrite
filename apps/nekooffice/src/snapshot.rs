//! Immutable locale state published to UI consumers. Equality covers every
//! field, including preference and diagnostics, so preference-only changes
//! still produce a new generation.

use nekooffice_localization::{
    CatalogSet, Diagnostic, Message, RenderError, ResolveError, ResolvedCatalog,
};
use nekooffice_localization::{LanguageTag, LocalePreference};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LocaleGeneration(u64);

impl LocaleGeneration {
    pub const fn initial() -> Self {
        Self(0)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocaleSnapshot {
    generation: LocaleGeneration,
    preference: LocalePreference,
    resolved: ResolvedCatalog,
}

impl LocaleSnapshot {
    pub fn bootstrap() -> Self {
        let catalogs = nekooffice_localization::builtin::builtin_catalogs()
            .expect("built-in localization catalogs validate");
        let en = LanguageTag::parse("en").expect("english tag");
        let resolved = catalogs
            .resolve_system_candidates(&[en])
            .expect("english catalog resolves");
        Self {
            generation: LocaleGeneration::initial(),
            preference: LocalePreference::System,
            resolved,
        }
    }

    pub fn from_resolved(
        generation: LocaleGeneration,
        preference: LocalePreference,
        resolved: ResolvedCatalog,
    ) -> Self {
        Self {
            generation,
            preference,
            resolved,
        }
    }

    pub fn generation(&self) -> LocaleGeneration {
        self.generation
    }

    pub fn preference(&self) -> &LocalePreference {
        &self.preference
    }

    pub fn resolved_tag(&self) -> &LanguageTag {
        self.resolved.resolved_tag()
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        self.resolved.diagnostics()
    }

    pub fn render(&self, message: &Message) -> Result<String, RenderError> {
        self.resolved.render(message)
    }

    pub fn resolved_catalog(&self) -> ResolvedCatalog {
        self.resolved.clone()
    }

    pub fn next_generation(&self) -> Option<LocaleGeneration> {
        self.generation.next()
    }

    /// Returns a new snapshot only when every field differs; identical re-reads
    /// suppress publication, while preference-only changes advance generation.
    pub fn advance(&self, preference: LocalePreference, resolved: ResolvedCatalog) -> Option<Self> {
        let candidate = Self::from_resolved(self.generation, preference, resolved);
        (candidate != *self)
            .then(|| self.generation.next())
            .flatten()
            .map(|generation| {
                let preference = candidate.preference.clone();
                let resolved = candidate.resolved.clone();
                Self {
                    generation,
                    preference,
                    resolved,
                }
            })
    }

    pub fn with_generation(
        &self,
        generation: LocaleGeneration,
        preference: LocalePreference,
        resolved: ResolvedCatalog,
    ) -> Self {
        Self {
            generation,
            preference,
            resolved,
        }
    }

    pub fn system_resolved(&self, catalogs: &CatalogSet) -> Result<ResolvedCatalog, ResolveError> {
        let en = LanguageTag::parse("en").map_err(|_| ResolveError::NoCandidates)?;
        catalogs.resolve_system_candidates(&[en])
    }
}
