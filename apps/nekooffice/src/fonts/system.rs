//! Foreground re-read for an explicitly selected System font source. Bundled
//! never scans, so this effect is a no-op unless the source is System.

use nsh_core::platform::Lifecycle;
use nsh_core::prelude::*;

use super::FontService;

pub(super) fn bind_foreground(font: FontService) {
    cleanup(move || font.dispose());
    let previously_active = signal(matches!(lifecycle(), Lifecycle::Active));
    effect(move || {
        let active = matches!(lifecycle(), Lifecycle::Active);
        if active && !previously_active.get() {
            font.refresh_system();
        }
        if previously_active.get() != active {
            previously_active.set(active);
        }
    });
}
