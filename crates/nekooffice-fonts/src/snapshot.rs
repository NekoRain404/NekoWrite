//! Pure resolution matrix and immutable snapshots. Generations advance only
//! when effective preview font choices change; diagnostics use their own
//! revision so a refresh/notice never invalidates font consumers.

use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::{BundledCatalogState, Catalog, FontFamily};
use crate::model::{AppliedFont, FontFamilyName, FontRole};
use crate::preference::{FontPreference, FontPreferenceState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct FontGeneration(u64);

impl FontGeneration {
    pub fn get(self) -> u64 {
        self.0
    }

    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct FontDiagnosticsRevision(u64);

impl FontDiagnosticsRevision {
    pub fn get(self) -> u64 {
        self.0
    }

    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontKind {
    Selected,
    Default,
    PlatformDefault,
    FallbackBundled,
    FallbackPlatform,
    Pending,
    Unverifiable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontRoleResolution {
    pub requested: Option<FontFamilyName>,
    pub applied: AppliedFont,
    pub kind: FontKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CjkResolution {
    pub requested: Option<FontFamilyName>,
    pub applied: AppliedFont,
    pub kind: FontKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontNotice {
    BundledNotPackaged,
    BundledCatalogInvalid,
    InvalidPreference,
    FutureSource,
    FallbackBundled {
        requested: FontFamilyName,
        fallback: FontFamilyName,
    },
    FallbackPlatform {
        requested: FontFamilyName,
    },
    SystemScanFailed {
        kept_last_verified: bool,
    },
    NoSystemFonts,
    VerificationFailed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScanState {
    #[default]
    Unloaded,
    Loading,
    Loaded,
    Failed {
        kept_last_verified: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerificationState {
    Checking,
    Verified,
    Missing,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemResolutionState {
    pub scan: ScanState,
    pub catalog: Option<Catalog>,
    pub verifications: BTreeMap<String, VerificationState>,
}

#[derive(Clone, Debug)]
pub struct FontResolverInputs<'a> {
    pub preference: &'a FontPreference,
    pub preference_state: FontPreferenceState,
    pub locale: &'a str,
    pub bundled: &'a BundledCatalogState,
    pub system: &'a SystemResolutionState,
    pub previous: Option<&'a FontSnapshot>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolutionFields {
    pub cjk: CjkResolution,
    pub roles: [FontRoleResolution; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontSnapshot {
    pub generation: FontGeneration,
    pub diagnostics_revision: FontDiagnosticsRevision,
    pub preference_state: FontPreferenceState,
    pub cjk: CjkResolution,
    pub roles: [FontRoleResolution; 3],
    pub notices: Vec<FontNotice>,
    pub bundled_available: bool,
    pub bundled_not_packaged: bool,
    pub bundled_invalid: bool,
    pub bundled_families: Vec<FontFamily>,
    pub system_families: Vec<FontFamily>,
    pub system_scan: ScanState,
    pub checking_families: Vec<FontFamilyName>,
}

impl FontSnapshot {
    pub fn role(&self, role: FontRole) -> &FontRoleResolution {
        match role {
            FontRole::Ui => &self.roles[0],
            FontRole::SourceView => &self.roles[1],
            FontRole::EditorView => &self.roles[2],
        }
    }

    /// True only when every applied face is truly unchanged. Pending checks
    /// retain the previous committed applied face, so diagnostics cannot hide
    /// an applied-font change behind a skipped comparison.
    pub fn effective_eq(&self, other: &Self) -> bool {
        self.cjk.applied == other.cjk.applied
            && self
                .roles
                .iter()
                .zip(other.roles.iter())
                .all(|(left, right)| left.applied == right.applied)
    }

    pub fn assemble(
        generation: FontGeneration,
        diagnostics_revision: FontDiagnosticsRevision,
        inputs: &FontResolverInputs<'_>,
    ) -> Self {
        let mut notices = Vec::new();
        let (bundled_catalog, bundled_available, bundled_not_packaged, bundled_invalid) =
            match inputs.bundled {
                BundledCatalogState::Available(catalog) => (Some(catalog), true, false, false),
                BundledCatalogState::NotPackaged => {
                    notices.push(FontNotice::BundledNotPackaged);
                    (None, false, true, false)
                }
                BundledCatalogState::Invalid(_) => {
                    notices.push(FontNotice::BundledCatalogInvalid);
                    (None, false, false, true)
                }
            };
        if inputs.preference_state == FontPreferenceState::InvalidPreference {
            notices.push(FontNotice::InvalidPreference);
        }
        if inputs.preference_state == FontPreferenceState::FutureSource {
            notices.push(FontNotice::FutureSource);
        }
        if let ScanState::Failed { kept_last_verified } = inputs.system.scan {
            notices.push(FontNotice::SystemScanFailed { kept_last_verified });
        }
        if let Some(catalog) = &inputs.system.catalog
            && inputs.system.scan == ScanState::Loaded
            && catalog.is_empty()
        {
            notices.push(FontNotice::NoSystemFonts);
        }
        let (cjk, roles) = super::resolve::resolve(inputs, bundled_catalog, &mut notices);
        dedupe_notices(&mut notices);
        Self {
            generation,
            diagnostics_revision,
            preference_state: inputs.preference_state,
            cjk,
            roles,
            notices,
            bundled_available,
            bundled_not_packaged,
            bundled_invalid,
            bundled_families: bundled_catalog
                .map(|catalog| catalog.families().cloned().collect())
                .unwrap_or_default(),
            system_families: inputs
                .system
                .catalog
                .as_ref()
                .map(|catalog| catalog.families().cloned().collect())
                .unwrap_or_default(),
            system_scan: inputs.system.scan,
            checking_families: inputs
                .system
                .verifications
                .iter()
                .filter_map(|(family, state)| {
                    (*state == VerificationState::Checking)
                        .then(|| FontFamilyName::parse(family).ok())
                        .flatten()
                })
                .collect(),
        }
    }

    pub fn with_identity(
        mut self,
        generation: FontGeneration,
        diagnostics_revision: FontDiagnosticsRevision,
    ) -> Self {
        self.generation = generation;
        self.diagnostics_revision = diagnostics_revision;
        self
    }
}

fn dedupe_notices(notices: &mut Vec<FontNotice>) {
    let mut seen = BTreeSet::new();
    notices.retain(|notice| seen.insert(format!("{notice:?}")));
}
