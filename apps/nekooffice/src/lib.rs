//! NekoOffice product workspace bootstrap (NKO-100): one native NSH/GTK4
//! window with fixed route and navigation command registries. NKO-101 and the
//! rest of the product shell are not wired in this slice.

pub mod app;
pub mod appearance;
pub mod command;
pub mod engine_startup;
pub mod fonts;
pub mod identity;
pub mod localization;
pub mod note;
pub mod route;
pub mod selector;
mod settings;
pub mod snapshot;
pub mod startup_migration;
mod trash;

/// NKO-102 document session/write-queue state; NKO-101 wires the UI to it.
pub use nekooffice_docs as docs;

pub use app::{App, AppProps};
