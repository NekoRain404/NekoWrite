//! Pure font preference, catalog, resolution and snapshot domain. This crate
//! never reads files or touches rendering; platform adapters own enumeration.

mod catalog;
mod model;
mod port;
mod preference;
mod resolve;
mod snapshot;

pub use catalog::{
    BundledCatalogState, BundledError, BundledManifest, BundledResource, Catalog, CatalogFailure,
    CatalogOutcome, Coverage, FontFamily, FontMetadata, FontVariant, FontconfigLimits, LIMITS,
    Monospace, SystemCatalog, validate_bundled,
};
pub use model::{AppliedFont, FontFamilyName, FontRole, FontSelection, FontSource};
pub use port::{
    CancelFlag, FamilyVerification, FontCatalogPort, FontRefreshCapability, REFRESH_CAPABILITY,
    SystemCatalogRequest,
};
pub use preference::{
    FontField, FontFieldMismatch, FontFieldUpdate, FontFieldValue, FontPreference,
    FontPreferenceState, PreferenceFields, WireValue, decode_preference, repair_invalid_fields,
};
pub use snapshot::{
    CjkResolution, FontDiagnosticsRevision, FontGeneration, FontKind, FontNotice,
    FontResolverInputs, FontRoleResolution, FontSnapshot, ResolutionFields, ScanState,
    SystemResolutionState, VerificationState,
};
