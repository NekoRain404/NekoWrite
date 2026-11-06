//! The kernel's answer to "is the engine this host started still running?".
//!
//! A module of its own because the question has its own reason to change: it is a reading of the
//! process table, and what it must rule out — a pid the kernel has handed to somebody else, a
//! process group that still has the engine's own subprocesses in it, a zombie whose parent has not
//! collected it — is a property of this platform rather than of the launch or of any pipe.
//! [`super`]'s other children are about starting an engine and hearing from it; this is the one
//! consulted long afterwards, where a claim held on a dead process would refuse the next start.
//!
//! **One question, three readings.** Linux reads `/proc/<pid>/stat`, which is the only one of the
//! three that also carries a start time and a zombie state. Other Unixes have no `/proc` here and
//! use `kill -0`, which answers existence without delivering a signal. Windows has no signal call
//! this crate may make (it holds no `windows`/`windows-sys` dependency and `#![deny(unsafe_code)]`
//! rules out `OpenProcess` through a hand-written binding), so it asks the OS's own process table
//! with `tasklist`. Each branch is the strongest reading its kernel offers, and the rules below
//! about which mistakes are safe do not change between them.
//!
//! Nothing here signals anything or reads a stream: it is the reading a *claim* is freed by, and
//! the whole of what makes it safe is that it answers about a process rather than about this host's
//! memory of having started one.

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::io;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(all(not(target_os = "linux"), unix))]
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "linux"))]
use std::process::{Command, Stdio};

/// The engine process, as the kernel names it: the pid it was spawned with, and — where the kernel
/// offers it — the moment that pid's process started.
///
/// **The one question this answers is the one a claim cannot answer from memory.** §3.4 refuses a
/// second engine on one (agent, profile, vault), and that refusal is honest only while the first
/// engine is *there*. An engine that exits on its own leaves a claim this host still holds, and the
/// next start — the only way a user gets an engine back — is refused on behalf of a process that no
/// longer exists. Answering it means asking about the process rather than about the host's memory of
/// having started one; the epoch the registry keeps is a name, not a fact about a process table.
///
/// **Why not the process group.** `kill(-pgid, 0)` — or a scan of `/proc` by group — answers "is any
/// member of this group still alive", and every subprocess the engine spawned is a member: a dead
/// engine that left a tool subprocess behind would read as alive, which is the same wedge wearing a
/// different process. **Why not the pid alone.** The kernel hands a number out again once it has
/// wrapped (`/proc/sys/kernel/pid_max` is 4194304 here, and a long-lived session allocates pids
/// continuously), so a check that accepted a reused number would keep a start refused on behalf of a
/// process this host never started — §6.3's rule that only the processes this host started may be
/// signalled has the same shape here, where the stake is a claim. On the platforms that expose no
/// start time the identity is the pid alone, which can only err toward *running* — a refused start
/// the next attempt clears — and never toward freeing a claim held on a stranger. **Why not a flag
/// the supervisor sets.** A flag is the host's own recollection that it observed an exit, and this
/// reading can be asked of the kernel again at any moment by anyone.
///
/// **An exited process is gone, whether or not it has been reaped.** `/proc/<pid>` is present for a
/// zombie and reads `Z`, and a zombie is not an engine: the reap is the supervisor's business (see
/// `acp_transport`) and not this question's. That is deliberately the reading that does not depend
/// on the reap having happened yet — the machine this was written on had exactly that state, an
/// engine the host had started, exited and never collected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineProcess {
    pid: i32,
    /// Field 22 of `/proc/<pid>/stat`: the process's start time, in clock ticks since boot.
    ///
    /// Read once, while the pid is certainly this process's own, and compared on every later read:
    /// it is the whole of what makes a reused pid a *different* process rather than the same one.
    /// Only Linux exposes it through a readable interface; the other branches keep their identity
    /// in the pid and accept that a reused pid reads as running (the safe direction).
    #[cfg(target_os = "linux")]
    started_at: u64,
}

#[cfg(target_os = "linux")]
impl EngineProcess {
    /// The identity of a process this host has just spawned.
    ///
    /// `None` when the kernel would not say. A caller must treat that as *unknown* rather than as
    /// *gone*: §3.4's one-engine rule is what a claim protects, so a claim that cannot be judged
    /// stays claimed.
    pub fn of(pid: i32) -> Option<Self> {
        let stat = read_stat(pid).ok()?;
        Some(Self {
            pid,
            started_at: stat.started_at,
        })
    }

    /// The kernel's own answer to "is the engine this host started still running?"
    ///
    /// `false` is the answer that frees a claim, so every arm that cannot *prove* the process is gone
    /// answers `true`:
    ///
    /// - the entry is there under this process's own start time, and its state is neither `Z` (exited,
    ///   not yet reaped) nor `X` (dead): running;
    /// - there is no such entry (`ENOENT`): the kernel has no such process, and its pid is free for
    ///   the next one;
    /// - the entry is there under a *different* start time: this number belongs to somebody else now,
    ///   and the process this identity was taken from is gone;
    /// - anything else — no `/proc` at all, an entry this process may not read, a format this reader
    ///   does not know — is not provable, so it reads as running. A wrong "gone" is how two engines
    ///   end up writing one profile, and a wrong "running" costs one refused start that the next
    ///   attempt clears.
    pub fn is_running(&self) -> bool {
        match read_stat(self.pid) {
            Ok(stat) => stat.started_at == self.started_at && !stat.has_exited(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(_) => true,
        }
    }
}

/// The same question, asked without `/proc`.
///
/// Neither branch can carry a start-time token, so a pid reused after wrapping reads as alive.
/// That is the direction the whole module prefers: it costs a refused start, never a second
/// engine on one profile. What it does *not* do is answer `true` forever — every call asks the
/// platform again, so a process that exits reads as gone on the next check.
#[cfg(not(target_os = "linux"))]
impl EngineProcess {
    /// The identity of a process this host has just spawned.
    ///
    /// `None` only when the platform says the pid is not there. A probe that cannot answer still
    /// produces an identity: dropping it would make [`Self::is_running`]'s caller treat the engine
    /// as running with nothing left to re-ask, which is the permanent-`true` state this branch
    /// exists to remove.
    pub fn of(pid: i32) -> Option<Self> {
        match process_exists(pid) {
            Some(false) => None,
            Some(true) | None => Some(Self { pid }),
        }
    }

    /// Whether the process this identity was taken from is still there.
    ///
    /// `false` is the answer that frees a claim, so a probe that cannot answer is *unknown* and
    /// reads as running — and is asked again rather than remembered.
    pub fn is_running(&self) -> bool {
        process_exists(self.pid).unwrap_or(true)
    }
}

/// Whether `pid` names a live process, or `None` when the platform would not say.
///
/// `kill -0` is the existence probe POSIX defines: no signal is delivered, and `EPERM` still proves
/// the process exists. The binary is probed like [`super::shutdown`]'s because a merged-usr
/// distribution may keep it under either spelling, and the exit status alone is not enough — the
/// diagnostic distinguishes "no such process" from "not permitted", and the latter is alive.
#[cfg(all(not(target_os = "linux"), unix))]
fn process_exists(pid: i32) -> Option<bool> {
    const CANDIDATES: [&str; 2] = ["/bin/kill", "/usr/bin/kill"];
    let binary = CANDIDATES
        .iter()
        .map(Path::new)
        .find(|path| path.is_file())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("kill"));
    let output = Command::new(binary)
        .arg("-0")
        .arg(pid.to_string())
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .ok()?;
    if output.status.success() {
        return Some(true);
    }
    let diagnostic = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
    if diagnostic.contains("permitted") {
        Some(true)
    } else if diagnostic.contains("no such process") {
        Some(false)
    } else {
        // A wording this reader does not know is not proof of absence.
        None
    }
}

/// Whether `pid` names a live process, or `None` when the platform would not say.
///
/// Windows has neither `/proc` nor a signal the crate can send without `unsafe`, and it has no
/// `windows-sys` dependency to call `OpenProcess` through. `tasklist` is the operating system's own
/// process table, filtered to the one pid; a successful run that shows no matching row is the
/// platform saying the process is gone. `CREATE_NO_WINDOW` keeps the console program from flashing
/// a window in this GUI process, the same reason `commands::system` passes it to `reg.exe`.
#[cfg(windows)]
fn process_exists(pid: i32) -> Option<bool> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // `tasklist.exe` is in System32; PATH is not guaranteed to carry it under a
    // reduced GUI environment, so the absolute spelling is preferred when the
    // system root is readable.
    let program = std::env::var("SystemRoot")
        .map(|root| format!(r"{root}\System32\tasklist.exe"))
        .unwrap_or_else(|_| "tasklist".to_string());
    let expected = pid.to_string();
    let filter = format!("PID eq {expected}");
    let output = Command::new(program)
        .args(["/FI", filter.as_str(), "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    // A matching row is `"image.exe","1234",...`; no match prints a single
    // `INFO:` line, which has no second CSV field and therefore matches nothing.
    let found = String::from_utf8_lossy(&output.stdout).lines().any(|line| {
        line.split(',')
            .nth(1)
            .map(|field| field.trim().trim_matches('"') == expected)
            .unwrap_or(false)
    });
    Some(found)
}

/// The two fields of `/proc/<pid>/stat` this module judges by.
#[cfg(target_os = "linux")]
struct ProcessStat {
    /// Field 3: `R`, `S`, `D`, `Z`, `T`, `t`, `X`, … — one letter, as `proc(5)` lists them.
    state: char,
    /// Field 22, in clock ticks since boot.
    started_at: u64,
}

#[cfg(target_os = "linux")]
impl ProcessStat {
    /// Whether the kernel has this process down as finished. `Z` is the state a process the parent
    /// has not collected yet is in; `X` is the one it takes when it is being torn down.
    fn has_exited(&self) -> bool {
        matches!(self.state, 'Z' | 'X')
    }
}

/// One reading of `/proc/<pid>/stat`.
///
/// Parsed from the **last** `)`: field 2 is the command name in parentheses, and a name may contain
/// both spaces and parentheses of its own (`grep -E '(a|b)'` is one), so splitting on whitespace from
/// the left reads a name's words as fields.
#[cfg(target_os = "linux")]
fn read_stat(pid: i32) -> io::Result<ProcessStat> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let tail = text
        .rsplit_once(')')
        .map(|(_, tail)| tail)
        .unwrap_or_default();
    let mut fields = tail.split_whitespace();
    let state = fields.next().and_then(|field| field.chars().next());
    // The remaining fields start at ppid (4), so the twentieth of them is starttime (22).
    let started_at = fields.nth(18).and_then(|field| field.parse().ok());
    match (state, started_at) {
        (Some(state), Some(started_at)) => Ok(ProcessStat { state, started_at }),
        // A stat file whose shape this reader does not know is *unreadable* rather than "gone": the
        // caller's rule for an answer it cannot read is the safe one.
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "this reader did not recognise the fields of /proc/<pid>/stat",
        )),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod engine_process_tests {
    use super::*;
    use std::path::Path;
    use std::process::{Child, Command};
    use std::time::{Duration, Instant};

    /// The reading is about a process this host started, so the tests start one: a child of this test
    /// process, which is the same relationship the transport has to the engine.
    fn spawn_a_child() -> Child {
        Command::new("/bin/sh")
            .arg("-c")
            .arg("sleep 30")
            .spawn()
            .expect("a child to judge")
    }

    fn wait_until(mut done: impl FnMut() -> bool, what: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_running_process_reads_as_running() {
        let mut child = spawn_a_child();
        let engine =
            EngineProcess::of(child.id() as i32).expect("the kernel names a process it has");
        assert!(
            engine.is_running(),
            "a child that is asleep in front of this test is running"
        );
        let _ = child.wait();
    }

    /// The state the machine this was written on was in: an engine the host had started, exited on
    /// its own and never collected. A zombie is not an engine, and a reading that called it one would
    /// leave the next start refused for as long as the app ran.
    #[test]
    fn an_exited_process_reads_as_gone_before_its_parent_reaps_it() {
        let mut child = spawn_a_child();
        let pid = child.id() as i32;
        let engine = EngineProcess::of(pid).expect("the kernel names a process it has");
        assert!(engine.is_running());

        child.kill().expect("SIGKILL to a child of this test");
        wait_until(
            || read_stat(pid).map(|stat| stat.has_exited()).unwrap_or(true),
            "the kernel to record the exit",
        );

        // The positive control, and the whole reason this case is a *reading* rather than an
        // absence: the entry is still there — `/proc/<pid>` is a zombie's directory too — so what
        // `is_running` answered was about the state, not about the file having gone away.
        assert!(
            Path::new(&format!("/proc/{pid}/stat")).exists(),
            "a process killed and not yet waited for is still in the table as a zombie"
        );
        assert!(
            !engine.is_running(),
            "an exited process is not an engine, whether or not this host has collected it"
        );

        // And once it is reaped, the pid is gone from the table altogether — the same answer, from
        // the other reading.
        let _ = child.wait();
        assert!(!engine.is_running(), "a reaped process is gone");
    }

    /// Pid reuse, and the guard against it: the process is alive and in front of this test, and the
    /// identity is still not this engine's, because an identity carries the start time of the process
    /// it was taken from. The kernel hands a number out again once it has wrapped, and a claim kept on
    /// behalf of a process this host never started is a start refused for a stranger.
    ///
    /// Reuse itself cannot be arranged from a test; what is asserted is the reading the guard makes,
    /// on a live process whose start time is wrong by one tick.
    #[test]
    fn a_pid_carrying_another_processs_start_time_is_not_this_engine() {
        let mut child = spawn_a_child();
        let pid = child.id() as i32;
        let real = read_stat(pid)
            .expect("a live child has a stat line")
            .started_at;
        let ours = EngineProcess {
            pid,
            started_at: real,
        };
        let somebody_elses = EngineProcess {
            pid,
            started_at: real + 1,
        };
        assert!(
            ours.is_running(),
            "the control: this identity is this process"
        );
        assert!(
            !somebody_elses.is_running(),
            "the same number under a different start time is a different process"
        );
        let _ = child.wait();
    }

    #[test]
    fn a_pid_the_kernel_does_not_have_is_gone_and_is_not_an_identity() {
        // Above `/proc/sys/kernel/pid_max`, so no process can hold it.
        assert!(
            EngineProcess::of(i32::MAX).is_none(),
            "a process that is not there has no identity to read"
        );
        let absent = EngineProcess {
            pid: i32::MAX,
            started_at: 0,
        };
        assert!(!absent.is_running());
    }
}
