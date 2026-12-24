//! Subordinate root-session adapter: this module only asks RootSession for a
//! settings consumer and never touches VerifiedRoot's platform port directly.

use nsh_core::prelude::*;

use crate::startup_migration::root_session::{RootSession, SettingsConsumerGuard};

pub(crate) fn ready_generation(session: Stored<RootSession>) -> Option<u64> {
    session.with(|session| {
        if session.is_invalid() || session.has_pending() || session.is_rechecking() {
            return None;
        }
        session.current().map(|root| root.generation().get())
    })
}

pub(crate) fn acquire(session: Stored<RootSession>) -> Option<SettingsConsumerGuard> {
    session.with(|session| session.settings_consumer())
}
