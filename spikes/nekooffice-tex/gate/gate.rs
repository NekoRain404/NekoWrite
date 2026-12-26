//! NKO-018.1 Linux Tectonic provider gate (spike-only, std only).
//! Compiled with rustc --edition=2024; no external crates or Cargo.

mod preflight;
mod publish;
mod sha256;
mod sys;
mod validation;
#[cfg(test)]
mod gate_tests;

use std::fmt;
use std::path::PathBuf;

pub const FIXED_ARGV: [&str; 9] = [
    "--untrusted",
    "--only-cached",
    "--keep-logs",
    "--outdir",
    "/out",
    "-b",
    "/bundle/bundle.ttb",
    "--",
    "/in/main.tex",
];

pub const MAX_ENTRIES: usize = 3;
pub const MAX_PDF_BYTES: u64 = 524_288;
pub const MAX_LOG_BYTES: u64 = 65_536;
pub const MAX_BLG_BYTES: u64 = 65_536;
pub const MAX_TOTAL_BYTES: u64 = 614_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputRejection {
    Entries,
    DuplicateName,
    EntryKind,
    Unsupported,
    TotalBytes,
    PdfTooLarge,
    LogTooLarge,
    BlgTooLarge,
    Sparse,
    UnexpectedEntry,
}

impl fmt::Display for OutputRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OutputRejected{{{self:?}}}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateError {
    ArtifactMissing(&'static str),
    ArtifactMismatch(&'static str),
    ArtifactUnsafe(&'static str),
    InvocationInvalid,
    SupervisorSetupFailed,
    CompileFailed,
    TectonicPanic,
    InternalFailure,
    TimedOut,
    Canceled,
    OutputFileSizeExceeded,
    OutputRejected(OutputRejection),
    PdfInvalid,
    ProcessTreeNotGone,
    TargetExists,
    PublishFailed(&'static str),
    CleanupFailed(Vec<String>),
}

impl fmt::Display for GateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArtifactMissing(n) => write!(f, "ArtifactMissing({n})"),
            Self::ArtifactMismatch(n) => write!(f, "ArtifactMismatch({n})"),
            Self::ArtifactUnsafe(n) => write!(f, "ArtifactUnsafe({n})"),
            Self::InvocationInvalid => write!(f, "InvocationInvalid"),
            Self::SupervisorSetupFailed => write!(f, "SupervisorSetupFailed"),
            Self::CompileFailed => write!(f, "CompileFailed"),
            Self::TectonicPanic => write!(f, "TectonicPanic"),
            Self::InternalFailure => write!(f, "InternalFailure"),
            Self::TimedOut => write!(f, "TimedOut"),
            Self::Canceled => write!(f, "Canceled"),
            Self::OutputFileSizeExceeded => write!(f, "OutputFileSizeExceeded"),
            Self::OutputRejected(r) => write!(f, "{r}"),
            Self::PdfInvalid => write!(f, "PdfInvalid"),
            Self::ProcessTreeNotGone => write!(f, "ProcessTreeNotGone"),
            Self::TargetExists => write!(f, "TargetExists"),
            Self::PublishFailed(r) => write!(f, "PublishFailed(reason={r})"),
            Self::CleanupFailed(left) => {
                write!(f, "CleanupFailed(leftover=[{}])", left.join(","))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishOutcome {
    Published,
    DurabilityUnknown,
}

impl fmt::Display for PublishOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Published => f.write_str("Published"),
            Self::DurabilityUnknown => f.write_str("Published/DurabilityUnknown"),
        }
    }
}

pub fn validate_invocation(args: &[String]) -> Result<(), GateError> {
    let slice: Vec<&str> = args.iter().map(String::as_str).collect();
    let expected: Vec<&str> = FIXED_ARGV.to_vec();
    if slice == expected {
        Ok(())
    } else {
        Err(GateError::InvocationInvalid)
    }
}

fn parse_flag(args: &[String], key: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == key)
        .map(|w| w[1].clone())
}

fn print_err(err: GateError) -> i32 {
    println!("ERR {err}");
    2
}

fn cmd_preflight(args: &[String]) -> i32 {
    let mode = parse_flag(args, "--mode").unwrap_or_default();
    let binary = PathBuf::from(parse_flag(args, "--binary").unwrap_or_default());
    let ttb = PathBuf::from(parse_flag(args, "--ttb").unwrap_or_default());
    let cache = PathBuf::from(parse_flag(args, "--format-cache").unwrap_or_default());
    match preflight::run(&mode, &binary, &ttb, &cache) {
        Ok(info) => {
            println!(
                "OK PREFLIGHT mode={} format_integrity={}",
                info.mode, info.format_integrity
            );
            0
        }
        Err(err) => print_err(err),
    }
}

fn cmd_invocation(args: &[String]) -> i32 {
    let mut rest: &[String] = args;
    if rest.first().map(String::as_str) == Some("--") {
        rest = &rest[1..];
    }
    match validate_invocation(rest) {
        Ok(()) => {
            println!("OK INVOCATION");
            0
        }
        Err(err) => print_err(err),
    }
}

// Invariant: validate-publish opens the harness-private base dir once and
// passes the same trusted dirfd to validate+publish. check-empty, inspect-out
// and cleanup still open the harness-private run path (trusted local harness
// root) via open_checked_dir + relative openat2; only publish/validate-publish
// use the bound base dirfd across validation and publication.
fn cmd_check_empty(args: &[String]) -> i32 {
    let base = PathBuf::from(parse_flag(args, "--base").unwrap_or_default());
    let rel = parse_flag(args, "--rel").unwrap_or_else(|| "out".into());
    match validation::check_empty(&base, &rel) {
        Ok(()) => {
            println!("OK EMPTY");
            0
        }
        Err(err) => print_err(err),
    }
}

fn cmd_inspect(args: &[String]) -> i32 {
    let base = PathBuf::from(parse_flag(args, "--base").unwrap_or_default());
    let rel = parse_flag(args, "--rel").unwrap_or_else(|| "out".into());
    let bounded = PathBuf::from(parse_flag(args, "--bounded-dir").unwrap_or_default());
    match validation::inspect_output(&base, &rel, &bounded) {
        Ok(report) => {
            for e in &report.entries {
                println!(
                    "ENTRY|{}|{}|{}|{}|{}",
                    e.name, e.kind, e.size, e.sha256, e.prefix
                );
            }
            println!("ENTRY_COUNT={}", report.entries.len());
            println!("TOTAL_BYTES={}", report.total_bytes);
            println!("SYMLINK_COUNT={}", report.symlink_count);
            0
        }
        Err(err) => print_err(err),
    }
}

fn cmd_validate_publish(args: &[String]) -> i32 {
    let base = PathBuf::from(parse_flag(args, "--base").unwrap_or_default());
    let out_rel = parse_flag(args, "--out-rel").unwrap_or_else(|| "out".into());
    let target_rel = parse_flag(args, "--target-rel").unwrap_or_else(|| "published".into());
    let target_name = parse_flag(args, "--target-name").unwrap_or_else(|| "main.pdf".into());
    let base_file = match sys::open_checked_dir(&base) {
        Ok(f) => f,
        Err(_) => return print_err(GateError::InternalFailure),
    };
    let validated = match validation::validate_output_at(&base_file, &out_rel) {
        Ok(v) => v,
        Err(err) => return print_err(err),
    };
    let outcome = match publish::publish(
        &base_file,
        &target_rel,
        &target_name,
        &validated.pdf_bytes,
        &publish::Hooks::default(),
    ) {
        Ok(o) => o,
        Err(err) => return print_err(err),
    };
    println!(
        "PDF_VALID=ok PDF_BYTES={} OUT_TOTAL_BYTES={} PUBLISH={} TARGET_REL={}/{}",
        validated.pdf_bytes.len(),
        validated.total_bytes,
        outcome,
        target_rel,
        target_name
    );
    0
}

fn cmd_cleanup(args: &[String]) -> i32 {
    let base = PathBuf::from(parse_flag(args, "--base").unwrap_or_default());
    let rels = parse_flag(args, "--rels").unwrap_or_default();
    let list: Vec<String> = rels
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    match publish::cleanup(&base, &list) {
        Ok(()) => {
            println!("CLEANUP=ok");
            0
        }
        Err(err) => print_err(err),
    }
}

fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("preflight") => cmd_preflight(&args[1..]),
        Some("check-invocation") => cmd_invocation(&args[1..]),
        Some("check-empty") => cmd_check_empty(&args[1..]),
        Some("inspect-out") => cmd_inspect(&args[1..]),
        Some("validate-publish") => cmd_validate_publish(&args[1..]),
        Some("cleanup") => cmd_cleanup(&args[1..]),
        _ => {
            eprintln!(
                "usage: gate <preflight|check-invocation|check-empty|inspect-out|validate-publish|cleanup> ..."
            );
            64
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(run(&args));
}
