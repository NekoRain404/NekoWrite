//! Headless tests for the NKO-118/129 read-only pending migration intent
//! review: visibility, exact copy/selectors, running/late-result lifecycle,
//! ticket/epoch exhaustion, escaping, read-only guarantees and regressions.

#![cfg(target_os = "linux")]

use super::*;

#[path = "reconciliation/locale.rs"]
mod locale;
#[path = "reconciliation/outcomes.rs"]
mod outcomes;
#[path = "reconciliation/regression.rs"]
mod regression;
#[path = "reconciliation/running.rs"]
mod running;
#[path = "reconciliation/support.rs"]
mod support;
#[path = "reconciliation/visibility.rs"]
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
