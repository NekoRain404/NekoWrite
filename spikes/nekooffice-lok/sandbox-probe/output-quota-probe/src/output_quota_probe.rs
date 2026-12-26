// NKO-120 output-quota / FSIZE partial-output / output-claim boundary spike.
// Spike-only: no product code, no frozen quota constants, does not complete
// NKO-120/116. All worker runs use the hardened supervisor copied read-only
// from qualification-probe (userns+mountns, noexec/nosuid/nodev binds, 16MiB
// /tmp, hard4096 limits, allow-clone BPF, caps=0, NoNewPrivs=1).
#[allow(dead_code)]
#[path = "bwrap.rs"]
mod bwrap;
#[allow(dead_code)]
#[path = "bpf.rs"]
mod bpf;
#[allow(dead_code)]
#[path = "allowlist.rs"]
mod allowlist;
#[allow(dead_code)]
#[path = "wire.rs"]
mod wire;
#[allow(dead_code)]
mod out_scan;
#[allow(dead_code)]
mod supervisor;
#[allow(dead_code)]
mod probe_core;
#[allow(dead_code)]
mod quota_check;
#[allow(dead_code)]
mod modes;
#[allow(dead_code)]
mod scan_tests;

use std::env;
use std::io;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("baseline") => modes::baseline_mode(&args[1..]),
        Some("fsize") => modes::fsize_mode(&args[1..]),
        Some("target-exists") => modes::target_exists_mode(&args[1..]),
        Some("quota-selftest") => scan_tests::selftest_mode(&args[1..]),
        _ => Err(io::Error::other(
            "usage: output_quota_probe <baseline|fsize|target-exists|quota-selftest> ...",
        )),
    };
    if let Err(error) = result {
        eprintln!("output_quota_probe: {error}");
        std::process::exit(1);
    }
}
