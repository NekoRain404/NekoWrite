//! Foreground binding for appearance. Re-reading both OS sources is
//! unconditional, independent of settings-root authorization and manual color.

use nsh_core::platform::Lifecycle;
use nsh_core::prelude::*;

use super::AppearanceService;

pub(super) fn bind_foreground(appearance: AppearanceService) {
    let lifetime = appearance;
    cleanup(move || lifetime.dispose());
    let previously_active = signal(matches!(lifecycle(), Lifecycle::Active));
    effect(move || {
        let active = matches!(lifecycle(), Lifecycle::Active);
        if active && !previously_active.get() {
            appearance.refresh_manual();
        }
        if previously_active.get() != active {
            previously_active.set(active);
        }
    });
}
