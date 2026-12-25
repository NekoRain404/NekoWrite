//! Supervised process-group lifecycle for the fixed NKO-120 fixture.

use super::{Grant, GrantState, read_proc_stat, scan_case_processes, signal_group};
use std::fs;
use std::io::{self, BufReader};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

const MAX_CLAIM_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    Revoked,
    Timeout,
    Disconnected,
    Cancelled,
}

#[derive(Debug)]
pub enum WaitOutcome {
    Exited(ExitStatus),
    TimedOut,
    Unconfirmed(String),
}

#[derive(Debug)]
pub enum StopOutcome {
    Confirmed {
        reason: StopReason,
        status: ExitStatus,
    },
    Unconfirmed {
        reason: StopReason,
        detail: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimError {
    Running,
    Unconfirmed,
    Revoked,
    Expired,
    Stopped(StopReason),
    Failed,
    OutputInvalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Running,
    Stopped,
    Unconfirmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProcessIdentity {
    pub(crate) pid: u32,
    pub(crate) pgid: u32,
    pub(crate) starttime: u64,
}

enum GroupCheck {
    Verified(u32),
    Exited(ExitStatus),
    Invalid(String),
}

#[derive(Debug)]
pub struct Supervised {
    pub(crate) child: Child,
    _status_stream: Option<BufReader<ChildStdout>>,
    identity: Option<ProcessIdentity>,
    grant: Grant,
    tools_kill: PathBuf,
    output_dir: PathBuf,
    output_path: PathBuf,
    case_token: String,
    fsize_limit: u64,
    stop_reason: Option<StopReason>,
    state: State,
    last_status: Option<ExitStatus>,
    last_detail: Option<String>,
}

impl Supervised {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        child: Child,
        status_stream: Option<BufReader<ChildStdout>>,
        identity: Option<ProcessIdentity>,
        grant: Grant,
        tools_kill: PathBuf,
        output_dir: PathBuf,
        output_path: PathBuf,
        case_token: String,
        fsize_limit: u64,
        initial_status: Option<ExitStatus>,
    ) -> Self {
        let (state, last_status) = match initial_status {
            Some(status) => (State::Stopped, Some(status)),
            None => (State::Running, None),
        };
        Self {
            child,
            _status_stream: status_stream,
            identity,
            grant,
            tools_kill,
            output_dir,
            output_path,
            case_token,
            fsize_limit,
            stop_reason: None,
            state,
            last_status,
            last_detail: None,
        }
    }

    pub fn pgid(&self) -> Option<u32> {
        self.identity.map(|identity| identity.pgid)
    }

    pub fn output_path(&self) -> &Path {
        &self.output_path
    }

    pub fn wait_for(&mut self, timeout: Duration) -> WaitOutcome {
        match self.state {
            State::Stopped => match self.last_status {
                Some(status) => WaitOutcome::Exited(status),
                None => WaitOutcome::Unconfirmed("stopped without an exit status".into()),
            },
            State::Unconfirmed => WaitOutcome::Unconfirmed(
                self.last_detail
                    .clone()
                    .unwrap_or_else(|| "previous stop outcome is unconfirmed".into()),
            ),
            State::Running => match self.poll_exit(timeout) {
                Ok(Some(status)) => {
                    self.state = State::Stopped;
                    self.last_status = Some(status);
                    WaitOutcome::Exited(status)
                }
                Ok(None) => WaitOutcome::TimedOut,
                Err(error) => {
                    let detail = format!("try_wait failed: {error}");
                    self.state = State::Unconfirmed;
                    self.last_detail = Some(detail.clone());
                    WaitOutcome::Unconfirmed(detail)
                }
            },
        }
    }

    pub fn stop(&mut self, reason: StopReason, grace: Duration) -> StopOutcome {
        self.stop_reason = Some(reason);
        match self.state {
            State::Stopped => {
                if let Some(status) = self.last_status {
                    return self.confirm_with_scan(reason, status);
                }
                return self.unconfirm_with(reason, "process stopped without an exit status");
            }
            State::Unconfirmed => {
                let detail = self
                    .last_detail
                    .clone()
                    .unwrap_or_else(|| "previous stop outcome is unconfirmed".into());
                return StopOutcome::Unconfirmed { reason, detail };
            }
            State::Running => {}
        }
        let pgid = match self.verify_group() {
            GroupCheck::Verified(pgid) => pgid,
            GroupCheck::Exited(status) => return self.confirm_with_scan(reason, status),
            GroupCheck::Invalid(detail) => return self.unconfirm_with(reason, &detail),
        };
        let _ = signal_group(&self.tools_kill, "-TERM", pgid);
        match self.poll_exit(grace) {
            Ok(Some(status)) => return self.confirm_with_scan(reason, status),
            Ok(None) => {}
            Err(error) => {
                return self.unconfirm_with(reason, &format!("try_wait failed: {error}"));
            }
        }
        let pgid = match self.verify_group() {
            GroupCheck::Verified(pgid) => pgid,
            GroupCheck::Exited(status) => return self.confirm_with_scan(reason, status),
            GroupCheck::Invalid(detail) => return self.unconfirm_with(reason, &detail),
        };
        let _ = signal_group(&self.tools_kill, "-KILL", pgid);
        let kill_wait = grace.max(Duration::from_millis(200));
        match self.poll_exit(kill_wait) {
            Ok(Some(status)) => self.confirm_with_scan(reason, status),
            Ok(None) => self.unconfirm_with(
                reason,
                &format!("process group {pgid} still running after SIGKILL"),
            ),
            Err(error) => self.unconfirm_with(reason, &format!("try_wait failed: {error}")),
        }
    }

    pub fn cancel(&mut self, grace: Duration) -> StopOutcome {
        self.stop(StopReason::Cancelled, grace)
    }

    pub fn revoke(&mut self, grant: &Grant, grace: Duration) -> StopOutcome {
        grant.revoke();
        self.grant.revoke();
        self.stop(StopReason::Revoked, grace)
    }

    pub fn claim_result(&mut self) -> Result<&Path, ClaimError> {
        match self.grant.state() {
            GrantState::Revoked => return Err(ClaimError::Revoked),
            GrantState::Expired => return Err(ClaimError::Expired),
            GrantState::Active => {}
        }
        match self.state {
            State::Running => return Err(ClaimError::Running),
            State::Unconfirmed => return Err(ClaimError::Unconfirmed),
            State::Stopped => {}
        }
        if let Some(reason) = self.stop_reason {
            return Err(match reason {
                StopReason::Revoked => ClaimError::Revoked,
                other => ClaimError::Stopped(other),
            });
        }
        match self.last_status {
            Some(status) if status.success() => {}
            _ => return Err(ClaimError::Failed),
        }
        if !self.output_is_valid() {
            return Err(ClaimError::OutputInvalid);
        }
        match scan_case_processes(&self.case_token) {
            Ok(processes) if processes.is_empty() => {}
            Ok(processes) => {
                let detail = format!("residual processes with case token: {processes:?}");
                self.state = State::Unconfirmed;
                self.last_detail = Some(detail);
                return Err(ClaimError::Unconfirmed);
            }
            Err(detail) => {
                self.state = State::Unconfirmed;
                self.last_detail = Some(detail);
                return Err(ClaimError::Unconfirmed);
            }
        }
        Ok(&self.output_path)
    }

    fn output_is_valid(&self) -> bool {
        let Ok(metadata) = fs::symlink_metadata(&self.output_path) else {
            return false;
        };
        if !metadata.file_type().is_file()
            || metadata.file_type().is_symlink()
            || metadata.nlink() != 1
        {
            return false;
        }
        let Ok(canonical_parent) = fs::canonicalize(&self.output_dir) else {
            return false;
        };
        let Ok(canonical_output) = fs::canonicalize(&self.output_path) else {
            return false;
        };
        if canonical_output.parent() != Some(canonical_parent.as_path())
            || canonical_output != canonical_parent.join("result.txt")
            || metadata.len() > self.fsize_limit
            || metadata.len() > MAX_CLAIM_BYTES
        {
            return false;
        }
        let Ok(bytes) = fs::read(&self.output_path) else {
            return false;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            return false;
        };
        let expected = format!("token={}", self.case_token);
        text.lines().next() == Some(expected.as_str())
    }

    fn verify_group(&mut self) -> GroupCheck {
        match self.child.try_wait() {
            Ok(Some(status)) => return GroupCheck::Exited(status),
            Ok(None) => {}
            Err(error) => return GroupCheck::Invalid(format!("try_wait failed: {error}")),
        }
        let Some(identity) = self.identity else {
            return GroupCheck::Invalid("child process identity unavailable".into());
        };
        let Some(stat) = read_proc_stat(identity.pid) else {
            return match self.child.try_wait() {
                Ok(Some(status)) => GroupCheck::Exited(status),
                Ok(None) => GroupCheck::Invalid(format!(
                    "no live /proc identity for child pid {}",
                    identity.pid
                )),
                Err(error) => GroupCheck::Invalid(format!("try_wait failed: {error}")),
            };
        };
        if stat.starttime != identity.starttime {
            return GroupCheck::Invalid(format!(
                "child pid {} starttime changed; refusing signal",
                identity.pid
            ));
        }
        if stat.pgrp != identity.pid || identity.pgid != stat.pgrp {
            return GroupCheck::Invalid(format!(
                "stale process group identity for child pid {}",
                identity.pid
            ));
        }
        GroupCheck::Verified(stat.pgrp)
    }

    fn poll_exit(&mut self, timeout: Duration) -> io::Result<Option<ExitStatus>> {
        let deadline = Instant::now()
            .checked_add(timeout)
            .unwrap_or_else(Instant::now);
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(Some(status));
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let remaining = deadline.saturating_duration_since(now);
            thread::sleep(remaining.min(Duration::from_millis(2)));
        }
    }

    fn confirm_with_scan(&mut self, reason: StopReason, status: ExitStatus) -> StopOutcome {
        match scan_case_processes(&self.case_token) {
            Ok(processes) if processes.is_empty() => self.confirm_with(reason, status),
            Ok(processes) => self.unconfirm_with(
                reason,
                &format!("residual processes with case token: {processes:?}"),
            ),
            Err(detail) => self.unconfirm_with(reason, &detail),
        }
    }

    fn confirm_with(&mut self, reason: StopReason, status: ExitStatus) -> StopOutcome {
        self.state = State::Stopped;
        self.last_status = Some(status);
        self.last_detail = None;
        StopOutcome::Confirmed { reason, status }
    }

    fn unconfirm_with(&mut self, reason: StopReason, detail: &str) -> StopOutcome {
        self.state = State::Unconfirmed;
        self.last_detail = Some(detail.to_owned());
        StopOutcome::Unconfirmed {
            reason,
            detail: detail.to_owned(),
        }
    }

    #[cfg(test)]
    pub(crate) fn corrupt_pgid_for_test(&mut self, pgid: u32) {
        if let Some(identity) = self.identity.as_mut() {
            identity.pgid = pgid;
        }
    }

    #[cfg(test)]
    pub(crate) fn corrupt_starttime_for_test(&mut self) {
        if let Some(identity) = self.identity.as_mut() {
            identity.starttime = identity.starttime.wrapping_add(1);
        }
    }
}

impl Drop for Supervised {
    fn drop(&mut self) {
        if matches!(self.state, State::Running) {
            let _ = self.stop(StopReason::Disconnected, Duration::from_millis(150));
        }
    }
}

#[cfg(test)]
pub(crate) fn read_pgrp(pid: u32) -> Option<u32> {
    read_proc_stat(pid).map(|stat| stat.pgrp)
}
