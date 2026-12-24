//! Localization module boundary. UI selects and renders through the runtime
//! service; no process-global locale is installed.

pub mod service;

pub use service::LocaleService;
