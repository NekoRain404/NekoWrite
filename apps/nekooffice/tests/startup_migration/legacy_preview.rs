//! Headless tests for the NKO-118/129 read-only legacy folder preview:
//! snapshot visibility, single-port flow, exact copy, retry, errors,
//! invalidation, late results, regressions and 960x640 reachability.

#![cfg(target_os = "linux")]

use super::*;

#[path = "legacy_preview/dynamic_layout.rs"]
mod dynamic_layout;
#[path = "legacy_preview/dynamic_locale.rs"]
mod dynamic_locale;
#[path = "legacy_preview/errors.rs"]
mod errors;
#[path = "legacy_preview/flow.rs"]
mod flow;
#[path = "legacy_preview/layout.rs"]
mod layout;
#[path = "legacy_preview/locale.rs"]
mod locale;
#[path = "legacy_preview/regression.rs"]
mod regression;
#[path = "legacy_preview/retry.rs"]
mod retry;
#[path = "legacy_preview/support.rs"]
mod support;
#[path = "legacy_preview/visibility.rs"]
mod visibility;

fn wait_present(app: &mut Headless, selector: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if app.screen().matches(selector)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector}; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_absent(app: &mut Headless, selector: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if !app.screen().matches(selector)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} to disappear; screen texts: {:?}",
                app.screen().texts()
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}
