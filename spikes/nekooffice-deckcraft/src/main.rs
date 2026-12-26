//! NKO-010 Deckcraft fixed-revision probe.
//!
//! Exercises only UI-independent crates: model, geom, text, pptx and engine. It records what the
//! fixed revision actually does for PPTX round trips, hidden slides and notes, unknown parts,
//! shape/text geometry, slide operations and hit testing. ODP is probed to confirm it is absent.

mod geometry_probe;
mod ops_probe;
mod pptx_probe;
mod report;
mod unknown_parts_probe;
mod zip_util;

use report::Report;

fn main() {
    let mut report = Report::default();
    pptx_probe::probe_pptx_roundtrip(&mut report);
    pptx_probe::probe_odp(&mut report);
    pptx_probe::probe_hidden_notes(&mut report);
    unknown_parts_probe::probe_unknown_parts(&mut report);
    geometry_probe::probe_geometry(&mut report);
    ops_probe::probe_slide_ops_hit(&mut report);
    println!(
        "SUMMARY | passed={} failed={}",
        report.passed, report.failed
    );
    if report.failed > 0 {
        std::process::exit(1);
    }
}
