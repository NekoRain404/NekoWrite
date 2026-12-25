//! Headless tests for the NKO-118/129 pending migration intent confirmation
//! flow: visibility, confirm/running/outcome surfaces, create-only recording,
//! cancellation, failure mapping, regressions and 960x640 reachability.

#![cfg(target_os = "linux")]

use super::*;

#[path = "migration_intent/flow.rs"]
mod flow;
#[path = "migration_intent/layout.rs"]
mod layout;
#[path = "migration_intent/locale.rs"]
mod locale;
#[path = "migration_intent/outcomes.rs"]
mod outcomes;
#[path = "migration_intent/regression.rs"]
mod regression;
#[path = "migration_intent/running.rs"]
mod running;
#[path = "migration_intent/support.rs"]
mod support;
#[path = "migration_intent/visibility.rs"]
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
