//! Pure appearance domain. No toolkit, filesystem, clock or async runtime lives
//! here; persistence and OS observation are injected by outer layers.

pub mod catalog;
pub mod coordinator;
pub mod preference;
pub mod snapshot;
pub mod tokens;

pub use catalog::{CatalogError, ThemeCatalog};
pub use coordinator::{ThemeCoordinator, ThemeError};
pub use preference::{
    AppearancePreference, ColorSchemeChoice, Observed, SystemColor, SystemMotion, ThemeId,
    ThemeIdError,
};
pub use snapshot::{EffectiveScheme, MotionDecision, Notice, ThemeGeneration, ThemeSnapshot};
pub use tokens::{Rgb, TokenId, base_tokens, contrast_ratio};
