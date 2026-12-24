//! Recycle-bin application service and Home panel. All filesystem work is
//! delegated to the platform port through a RootSession consumer guard.

pub mod copy;
mod delete_dialog;
pub mod panel;
pub mod service;

pub(crate) use panel::{trash_button, trash_panel};

#[cfg(test)]
mod tests;
