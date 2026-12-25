//! NKO-120 Linux worker isolation qualification spike (fixed harmless fixture).
//!
//! This is a process-level spike harness only. It is not a production
//! platform adapter and does not qualify real TeX, LOK or Agent processes.

use std::fmt;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub mod command;
pub mod profile;
pub mod runtime;
mod supervision;

pub use command::FixtureCase;
pub use profile::Profile;
pub use runtime::RuntimeFiles;
pub use supervision::{ClaimError, StopOutcome, StopReason, Supervised, WaitOutcome};

use supervision::ProcessIdentity;

#[cfg(test)]
#[path = "policy_tests.rs"]
mod policy_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProcStat {
    pub(crate) pgrp: u32,
    pub(crate) starttime: u64,
}

pub(crate) fn parse_child_pid(line: &str) -> Option<u32> {
    let key = "\"child-pid\"";
    let after_key = &line[line.find(key)? + key.len()..];
    let after_colon = &after_key[after_key.find(':')? + 1..];
    let digits: String = after_colon
        .trim_start()
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .collect();
    let pid = digits.parse::<u32>().ok()?;
    (pid > 0).then_some(pid)
}

pub(crate) fn read_proc_stat(pid: u32) -> Option<ProcStat> {
    let content = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let close = content.rfind(')')?;
    let mut fields = content[close + 1..].split_whitespace();
    let _state = fields.next()?;
    let _ppid = fields.next()?;
    let pgrp = fields.next()?.parse::<u32>().ok()?;
    let _session = fields.next()?;
    for _ in 0..15 {
        fields.next()?;
    }
    let starttime = fields.next()?.parse::<u64>().ok()?;
    Some(ProcStat { pgrp, starttime })
}

pub(crate) fn scan_case_processes(token: &str) -> Result<Vec<u32>, String> {
    let entries = fs::read_dir("/proc").map_err(|error| format!("read /proc: {error}"))?;
    let own = std::process::id();
    let needle = token.as_bytes();
    let mut found = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("read /proc entry: {error}"))?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        if pid == own {
            continue;
        }
        match fs::read(entry.path().join("cmdline")) {
            Ok(cmdline) => {
                if cmdline.split(|byte| *byte == 0).any(|arg| arg == needle) {
                    found.push(pid);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                // A process may exit between read_dir and read; a process
                // owned by another uid may be unreadable. Only a live
                // same-uid process we cannot inspect fails closed.
                let own_uid = fs::metadata("/proc/self/status")
                    .map(|metadata| std::os::unix::fs::MetadataExt::uid(&metadata))
                    .ok();
                let Ok(status) = fs::read_to_string(format!("/proc/{pid}/status")) else {
                    continue;
                };
                let pid_uid = status
                    .lines()
                    .find_map(|line| line.strip_prefix("Uid:"))
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(|uid| uid.parse::<u32>().ok());
                if pid_uid.is_some() && pid_uid == own_uid {
                    return Err(format!("read /proc/{pid}/cmdline: {error}"));
                }
            }
        }
    }
    found.sort_unstable();
    Ok(found)
}

pub(crate) fn signal_group(kill: &Path, signal: &str, pgid: u32) -> bool {
    let target = format!("-{pgid}");
    match Command::new(kill)
        .arg(signal)
        .arg("--")
        .arg(&target)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(status) => status.success(),
        Err(_) => false,
    }
}

pub(crate) fn abort_child(child: &mut Child) {
    match child.try_wait() {
        Ok(Some(_)) | Err(_) => return,
        Ok(None) => {}
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub const BWRAP: &str = "/usr/bin/bwrap";
pub const KILL: &str = "/usr/bin/kill";
pub const PRLIMIT: &str = "/usr/bin/prlimit";
pub const LDD: &str = "/usr/bin/ldd";

#[derive(Debug, Clone)]
pub struct HostTools {
    pub bwrap: PathBuf,
    pub kill: PathBuf,
    pub prlimit: PathBuf,
    pub ldd: PathBuf,
}

impl HostTools {
    pub fn system() -> Self {
        Self {
            bwrap: PathBuf::from(BWRAP),
            kill: PathBuf::from(KILL),
            prlimit: PathBuf::from(PRLIMIT),
            ldd: PathBuf::from(LDD),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isolation {
    Bubblewrap,
    None,
}

#[derive(Clone, Debug)]
pub struct LaunchPaths {
    pub fixture: PathBuf,
    pub input_dir: PathBuf,
    pub output_dir: PathBuf,
    pub bundle_dir: Option<PathBuf>,
    pub case_token: String,
    pub host_pid: u32,
    pub host_secret: PathBuf,
    pub host_probe: PathBuf,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchError {
    Unauthorized,
    IsolationUnavailable(String),
    InvalidPaths(String),
    Io(String),
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for LaunchError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantState {
    Active,
    Revoked,
    Expired,
}

#[derive(Debug, Clone)]
pub struct Grant {
    active: Arc<AtomicBool>,
    expires_at: Instant,
}

impl Grant {
    pub fn issue() -> Self {
        Self::issue_for(Duration::from_secs(300))
    }

    pub fn issue_for(ttl: Duration) -> Self {
        let expires_at = Instant::now().checked_add(ttl).unwrap_or_else(Instant::now);
        Self {
            active: Arc::new(AtomicBool::new(true)),
            expires_at,
        }
    }

    pub fn revoke(&self) {
        self.active.store(false, Ordering::SeqCst);
    }

    pub(crate) fn state(&self) -> GrantState {
        if !self.active.load(Ordering::SeqCst) {
            GrantState::Revoked
        } else if Instant::now() >= self.expires_at {
            GrantState::Expired
        } else {
            GrantState::Active
        }
    }

    pub fn is_active(&self) -> bool {
        self.state() == GrantState::Active
    }
}

fn executable_file(path: &std::path::Path) -> bool {
    fs::metadata(path)
        .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

fn check_tools(tools: &HostTools) -> Result<(), LaunchError> {
    for (label, path) in [
        ("bwrap", &tools.bwrap),
        ("kill", &tools.kill),
        ("prlimit", &tools.prlimit),
        ("ldd", &tools.ldd),
    ] {
        if !executable_file(path) {
            return Err(LaunchError::IsolationUnavailable(format!(
                "{label} missing or not executable at {}",
                path.display()
            )));
        }
    }
    Ok(())
}

pub fn launch_fixture(
    tools: &HostTools,
    isolation: Isolation,
    profile: Profile,
    paths: &LaunchPaths,
    case: FixtureCase,
    grant: Option<&Grant>,
) -> Result<Supervised, LaunchError> {
    let Some(grant) = grant else {
        return Err(LaunchError::Unauthorized);
    };
    if !grant.is_active() {
        return Err(LaunchError::Unauthorized);
    }
    if isolation != Isolation::Bubblewrap {
        return Err(LaunchError::IsolationUnavailable(
            "OS isolation is disabled".into(),
        ));
    }
    check_tools(tools)?;
    let paths = command::validate_paths(profile, paths, case)?;
    let runtime = RuntimeFiles::discover(&tools.ldd, &paths.fixture)
        .map_err(|error| LaunchError::IsolationUnavailable(format!("runtime files: {error}")))?;
    let output_path = paths.output_dir.join("result.txt");
    let mut child = command::build_command(tools, profile, &paths, &runtime, case)
        .spawn()
        .map_err(|error| {
            LaunchError::IsolationUnavailable(format!("spawn prlimit/bwrap failed: {error}"))
        })?;
    let Some(stdout) = child.stdout.take() else {
        abort_child(&mut child);
        return Err(LaunchError::IsolationUnavailable(
            "bwrap stdout pipe unavailable".into(),
        ));
    };
    let mut reader = BufReader::new(stdout);
    let mut status_line = String::new();
    match reader.read_line(&mut status_line) {
        Ok(0) => {
            abort_child(&mut child);
            return Err(LaunchError::IsolationUnavailable(
                "bwrap exited before reporting child-pid".into(),
            ));
        }
        Ok(_) => {}
        Err(error) => {
            abort_child(&mut child);
            return Err(LaunchError::Io(format!("read bwrap status: {error}")));
        }
    }
    let Some(child_pid) = parse_child_pid(&status_line) else {
        abort_child(&mut child);
        return Err(LaunchError::IsolationUnavailable(format!(
            "invalid bwrap status line: {status_line:?}"
        )));
    };

    let mut observed_starttime = None;
    let mut identity = None;
    let mut stopped_status = None;
    let deadline = Instant::now()
        .checked_add(Duration::from_millis(250))
        .unwrap_or_else(Instant::now);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                stopped_status = Some(status);
                break;
            }
            Ok(None) => {}
            Err(error) => {
                abort_child(&mut child);
                return Err(LaunchError::Io(format!("try_wait bwrap: {error}")));
            }
        }
        if let Some(stat) = read_proc_stat(child_pid) {
            if let Some(observed) = observed_starttime {
                if observed != stat.starttime {
                    abort_child(&mut child);
                    return Err(LaunchError::IsolationUnavailable(
                        "child pid identity changed before supervision".into(),
                    ));
                }
            } else {
                observed_starttime = Some(stat.starttime);
            }
            if stat.pgrp == child_pid {
                identity = Some(ProcessIdentity {
                    pid: child_pid,
                    pgid: stat.pgrp,
                    starttime: stat.starttime,
                });
                break;
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }
    if identity.is_none() && stopped_status.is_none() {
        abort_child(&mut child);
        return Err(LaunchError::IsolationUnavailable(
            "could not resolve supervised process group".into(),
        ));
    }
    Ok(Supervised::new(
        child,
        Some(reader),
        identity,
        grant.clone(),
        tools.kill.clone(),
        paths.output_dir.clone(),
        output_path,
        paths.case_token.clone(),
        profile.file_size,
        stopped_status,
    ))
}
