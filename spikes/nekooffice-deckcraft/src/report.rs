//! Pass/fail line reporter for the NKO-010 probe.

#[derive(Default)]
pub struct Report {
    pub passed: usize,
    pub failed: usize,
}

impl Report {
    pub fn check(&mut self, section: &str, ok: bool, detail: &str) {
        if ok {
            self.passed += 1;
        } else {
            self.failed += 1;
        }
        println!(
            "{} | {} | {}",
            if ok { "PASS" } else { "FAIL" },
            section,
            detail
        );
    }
}
