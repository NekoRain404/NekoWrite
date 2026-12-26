//! NKO-010 Deckcraft fixed-revision probe.
//!
//! Runs the built-in UI-independent probes by default, or `external <samples-dir> <out-dir>` to
//! run real fixtures through import/export/validate/hit probes and emit LO comparison metadata.

mod external_analysis;
mod external_probe;
mod geometry_probe;
mod ops_probe;
mod pptx_probe;
mod report;
mod unknown_parts_probe;
mod zip_util;

use std::path::Path;

use report::Report;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("external") {
        let samples = args.get(2).expect("usage: external <samples-dir> <out-dir>");
        let out = args.get(3).expect("usage: external <samples-dir> <out-dir>");
        external_probe::run_external(Path::new(samples), Path::new(out));
        return;
    }
    let mut report = Report::default();
    pptx_probe::probe_pptx_roundtrip(&mut report);
    pptx_probe::probe_odp(&mut report);
    pptx_probe::probe_hidden_notes(&mut report);
    unknown_parts_probe::probe_unknown_parts(&mut report);
    geometry_probe::probe_geometry(&mut report);
    ops_probe::probe_slide_ops_hit(&mut report);
    println!("SUMMARY | passed={} failed={}", report.passed, report.failed);
    if report.failed > 0 {
        std::process::exit(1);
    }
}
