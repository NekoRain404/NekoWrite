// Tectonic worker hardening qualification harness (spike-only, std only).
// Compiled with rustc --edition=2024; no Cargo or external crates.

mod case;
mod diag;
mod diag_probes;
mod ns;
mod procfs;
mod sample;
mod sandbox;
mod seccomp;

use std::env;
use std::io;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result: io::Result<()> = match args.first().map(String::as_str) {
        Some("case") => case::run(&args[1..]),
        Some("diag") => diag::diag(&args[1..]),
        Some("exec-child") => {
            println!("CHILD_EXEC_OK");
            Ok(())
        }
        _ => Err(io::Error::other(
            "usage: tectonic-hardening <case ...|diag ...|exec-child>",
        )),
    };
    if let Err(error) = result {
        eprintln!("tectonic-hardening: {error}");
        std::process::exit(1);
    }
}
