//! How a running engine is ended: the signal sent to its process group, and the grace it gets
//! before the next one.
//!
//! A module of its own because the sequence is a policy with a measurement behind it — §6.2's
//! 「先正常取消/退出再限时终止」, and the SDK's own `SHUTDOWN_GRACE_PERIOD` value that
//! [`SHUTDOWN_GRACE`] reproduces — and because this is where §6.3's rule is *enforced* rather than
//! described: [`signal_group`] names a process group by the id the host itself created and never by
//! name, because `pkill -f opencode` would reach the user's own installation, which this host never
//! started. What makes it change is a change in what a killed engine is owed, not in how it was
//! launched or in what it said while it ran.
//!
//! The two kernels spell "this group and its children" differently — a negative pid to `kill(1)`,
//! or [`taskkill /PID <pid> /T`](signal_group) on Windows — and both arms keep the same rule: only
//! the group this host's own spawn created is ever named.

use std::io;
#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(any(unix, windows))]
use std::process::Stdio;
use std::time::Duration;

/// How long the engine gets to exit on its own before the group is signalled.
///
/// The ACP SDK's own transport uses one second for exactly this
/// (`SHUTDOWN_GRACE_PERIOD` in `acp_agent.rs`), and we reproduce it because we
/// own the child here: §6.2 asks for 「先正常取消/退出再限时终止」, and a process
/// given no time at all cannot finish a write it had started — which §3.3 of
/// the plan cares about, since engines migrate their own session databases.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(1);

/// Signals a whole process group.
///
/// The negative pid is the group form, and it is deliberately the ONLY way this
/// module names a target: §6.3 forbids signalling by name, because
/// `pkill -f opencode` would reach the user's own installation, which this host
/// never started and has no business ending.
///
/// `kill(1)` is invoked rather than `libc::kill` because it needs no `unsafe` block, and the library
/// declares `#![deny(unsafe_code)]`: the alternative would be the first `unsafe` in the tree, for the
/// one call where a mistake ends other people's processes. (`libc` **is** a direct dependency —
/// `Cargo.toml` keeps it for the pty half of §4.3's native terminal — so the reason is the unsafe
/// block, not the dependency; this comment said the opposite until `docs/DOC-AUDIT.md` §6 read it
/// against the manifest.) The path is probed rather than assumed: the binary lives under `/bin` on
/// distributions that never merged `/usr`.
///
/// Windows has neither a signal call this crate may make nor a negative-pid group name; its own
/// group-termination command is `taskkill /PID <pid> /T /F`, and the arm below keeps the same rule
/// — a process tree this host created, never a name it found on the machine.
#[cfg(unix)]
pub fn signal_group(pgid: i32, signal: &str) -> io::Result<()> {
    const CANDIDATES: [&str; 2] = ["/usr/bin/kill", "/bin/kill"];
    let binary = CANDIDATES
        .iter()
        .map(Path::new)
        .find(|path| path.is_file())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("kill"));
    let status = std::process::Command::new(binary)
        .arg(signal)
        // Without `--`, a negative pid is read as a bundle of options.
        .arg("--")
        .arg(format!("-{pgid}"))
        // `kill` explains itself on stderr; the caller already knows what it
        // asked for, and this text must not reach the user's terminal.
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        // `Error::other` rather than `new(ErrorKind::Other, …)`: the same error, without the lint
        // that says the shorter constructor is the one to use. The line was
        // `new(ErrorKind::Other, …)` in `process.rs` before this file was split out of it, so
        // clippy reported `io_other_error` at the moved location; `Error::other` is identical in
        // effect and takes the report away with it.
        Err(io::Error::other(format!(
            "could not send {signal} to process group {pgid}"
        )))
    }
}

/// Ends the process tree Windows gave this host, by pid.
///
/// `CREATE_NEW_PROCESS_GROUP` makes the spawned child the leader and its pid the group id, so the
/// caller's `pgid` is the pid `taskkill` needs. `/T` walks the descendants for the same reason the
/// POSIX arm signals the group rather than one pid — a wrapper's children must not outlive it — and
/// `/F` is the only termination `taskkill` offers a console program, so the two signals the caller
/// sends (`-TERM`, then `-KILL` after [`SHUTDOWN_GRACE`]) both become a hard stop here. The grace
/// is already the wait *before* this call; what Windows loses is the chance to handle a graceful
/// signal, which it has no portable equivalent of.
///
/// The `signal` argument is accepted so both arms have one signature, and ignored: there is no
/// gentler termination to select. `CREATE_NO_WINDOW` keeps the console utility from flashing a
/// window in this GUI process, the same reason `commands::system` passes it to `reg.exe`.
#[cfg(windows)]
pub fn signal_group(pgid: i32, signal: &str) -> io::Result<()> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    use std::os::windows::process::CommandExt;

    let _ = signal;
    // `taskkill.exe` is in System32; a GUI launch may have a reduced PATH.
    let program = std::env::var("SystemRoot")
        .map(|root| format!(r"{root}\System32\taskkill.exe"))
        .unwrap_or_else(|_| "taskkill".to_string());
    let pid = pgid.to_string();
    let status = std::process::Command::new(program)
        .args(["/PID", pid.as_str(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "could not end process tree {pgid} with taskkill"
        )))
    }
}

/// No process-group signal exists on this target, and saying so is safer than
/// pretending the engine was ended.
#[cfg(not(any(unix, windows)))]
pub fn signal_group(pgid: i32, signal: &str) -> io::Result<()> {
    Err(io::Error::other(format!(
        "process-group signals are not supported on this platform; {signal} was not sent to {pgid}"
    )))
}
