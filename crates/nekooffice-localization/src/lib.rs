//! Pure UI-language resources for the Settings slice. No process-global locale
//! is read or written; callers pass immutable snapshots explicitly.

pub mod builtin;
pub mod catalog;
pub mod fallback;
pub mod language_tag;
pub mod message;
mod message_criticality;
mod message_criticality_engine_startup;
mod message_criticality_note;
mod message_criticality_tex_project;
mod message_criticality_writer;
pub mod message_id;
mod message_keys;
mod message_keys_engine_startup;
mod message_keys_startup_migration;
mod message_keys_writer;
mod message_metadata;
pub mod plural;

pub use catalog::{Catalog, CatalogError, RenderError, Template};
pub use fallback::{CatalogSet, Diagnostic, ResolveError, ResolvedCatalog};
pub use language_tag::{LanguageTag, LanguageTagError, LocalePreference};
pub use message::{Message, MessageArg, MessageId, PluralBranch, RawMessage, RawTemplate};
pub use plural::PluralCategory;
