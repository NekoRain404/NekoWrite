//! Headless tests for the read-only diagnostic report copy slice: check and
//! pending-migration review report text, clipboard outcomes, guarded pending
//! feedback, reset/invalidate lifecycle, regressions and 960x640 reachability.

#![cfg(target_os = "linux")]

use super::*;

#[path = "diagnostic_copy/check.rs"]
mod check;
#[path = "diagnostic_copy/layout.rs"]
mod layout;
#[path = "diagnostic_copy/lifecycle.rs"]
mod lifecycle;
#[path = "diagnostic_copy/review.rs"]
mod review;
#[path = "diagnostic_copy/support.rs"]
mod support;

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
