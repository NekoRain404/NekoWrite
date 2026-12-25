//! Linux `lp` candidate runner with bounded nonblocking output draining.
//!
//! The child only ever receives a pre-built temp path. Direct child kill is
//! paired with bounded reaping; pipe readers are closed after a short drain
//! grace so a descendant holding a pipe cannot hang submission.

use std::fmt;
use std::io::ErrorKind;
use std::os::fd::AsFd;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use nekooffice_storage::selected_file::CancelFlag;
use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use rustix::io::{Errno, read};

use crate::linux_print::args::{LpExitStatus, LpInvocation, LpRunOutcome};
use crate::linux_print::{LinuxLpPrintService, LpCommandRunner};
use crate::print_service::MAX_LP_OUTPUT_BYTES;
use crate::print_service::{
    PrintJobId, PrintServiceFailure, PrintServiceOutcome, PrintServiceStage, PrintTempCleanup,
};

const LP_DRAIN_GRACE: Duration = Duration::from_millis(100);
const LP_REAP_GRACE: Duration = Duration::from_millis(500);
const POLL_INTERVAL: Duration = Duration::from_millis(10);
const DRAIN_SLEEP: Duration = Duration::from_millis(2);
const READ_BUFFER: usize = 8192;
const DRAIN_CHUNKS_PER_POLL: usize = 16;

pub(super) fn run_system(
    runner: &SystemLpCommandRunner,
    invocation: &LpInvocation,
    cancel: &CancelFlag,
) -> LpRunOutcome {
    if cancel.is_cancelled() {
        return LpRunOutcome::CancelledBeforeStart;
    }
    let program = runner.program_path();
    let mut command = Command::new(program);
    command
        .args(super::args::lp_arguments(invocation))
        .env_clear()
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return LpRunOutcome::SpawnFailed {
                unavailable: error.kind() == ErrorKind::NotFound,
            };
        }
    };
    let Some(stdout) = child.stdout.take() else {
        return terminate_spawn_failure(&mut child);
    };
    let Some(stderr) = child.stderr.take() else {
        return terminate_spawn_failure(&mut child);
    };
    if !set_nonblocking(&stdout) || !set_nonblocking(&stderr) {
        return terminate_spawn_failure(&mut child);
    }
    let mut stdout_bytes = Vec::new();
    let mut stdout_truncated = false;
    let mut stderr_truncated = false;
    let mut stderr_seen = 0_usize;
    let mut stdout_eof = false;
    let mut stderr_eof = false;
    let deadline = Instant::now() + invocation.timeout();
    loop {
        drain_stdout(
            &stdout,
            &mut stdout_bytes,
            &mut stdout_truncated,
            &mut stdout_eof,
        );
        drain_stderr(
            &stderr,
            &mut stderr_seen,
            &mut stderr_truncated,
            &mut stderr_eof,
        );
        match child.try_wait() {
            Ok(Some(status)) => {
                let drain_until = Instant::now() + LP_DRAIN_GRACE;
                while Instant::now() < drain_until && !(stdout_eof && stderr_eof) {
                    drain_stdout(
                        &stdout,
                        &mut stdout_bytes,
                        &mut stdout_truncated,
                        &mut stdout_eof,
                    );
                    drain_stderr(
                        &stderr,
                        &mut stderr_seen,
                        &mut stderr_truncated,
                        &mut stderr_eof,
                    );
                    if stdout_eof && stderr_eof {
                        break;
                    }
                    thread::sleep(DRAIN_SLEEP);
                }
                return LpRunOutcome::Exited {
                    status: map_status(status),
                    stdout: stdout_bytes,
                    stdout_truncated,
                    stderr_truncated,
                };
            }
            Ok(None) => {}
            Err(_) => {
                let _ = child.kill();
                return LpRunOutcome::ReapUnconfirmed;
            }
        }
        if cancel.is_cancelled() {
            return if kill_and_reap(&mut child) {
                LpRunOutcome::CancelledAfterStart
            } else {
                LpRunOutcome::ReapUnconfirmed
            };
        }
        if Instant::now() >= deadline {
            return if kill_and_reap(&mut child) {
                LpRunOutcome::TimedOut
            } else {
                LpRunOutcome::ReapUnconfirmed
            };
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn terminate_spawn_failure(child: &mut Child) -> LpRunOutcome {
    let _ = child.kill();
    if kill_and_reap(child) {
        LpRunOutcome::SpawnFailed { unavailable: false }
    } else {
        LpRunOutcome::ReapUnconfirmed
    }
}

fn set_nonblocking<F: AsFd>(fd: F) -> bool {
    fcntl_getfl(&fd)
        .and_then(|flags| fcntl_setfl(&fd, flags | OFlags::NONBLOCK))
        .is_ok()
}

fn is_would_block(error: Errno) -> bool {
    error == Errno::AGAIN || error == Errno::WOULDBLOCK
}

fn drain_stdout<F: AsFd>(fd: F, output: &mut Vec<u8>, truncated: &mut bool, eof: &mut bool) {
    if *eof {
        return;
    }
    let mut buffer = [0_u8; READ_BUFFER];
    for _ in 0..DRAIN_CHUNKS_PER_POLL {
        match read(&fd, &mut buffer) {
            Ok(0) => {
                *eof = true;
                return;
            }
            Ok(count) => {
                let remaining = MAX_LP_OUTPUT_BYTES.saturating_sub(output.len());
                let take = remaining.min(count);
                if take > 0 {
                    output.extend_from_slice(&buffer[..take]);
                }
                if take < count {
                    *truncated = true;
                }
            }
            Err(error) if is_would_block(error) => return,
            Err(_) => {
                *eof = true;
                return;
            }
        }
    }
}

fn drain_stderr<F: AsFd>(fd: F, seen: &mut usize, truncated: &mut bool, eof: &mut bool) {
    if *eof {
        return;
    }
    let mut buffer = [0_u8; READ_BUFFER];
    for _ in 0..DRAIN_CHUNKS_PER_POLL {
        match read(&fd, &mut buffer) {
            Ok(0) => {
                *eof = true;
                return;
            }
            Ok(count) => {
                let remaining = MAX_LP_OUTPUT_BYTES.saturating_sub(*seen);
                let take = remaining.min(count);
                *seen = seen.saturating_add(take);
                if take < count {
                    *truncated = true;
                }
            }
            Err(error) if is_would_block(error) => return,
            Err(_) => {
                *eof = true;
                return;
            }
        }
    }
}

fn kill_and_reap(child: &mut Child) -> bool {
    let _ = child.kill();
    let deadline = Instant::now() + LP_REAP_GRACE;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) => {}
            Err(_) => return false,
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn map_status(status: ExitStatus) -> LpExitStatus {
    if let Some(signal) = status.signal() {
        LpExitStatus::Signaled(signal)
    } else {
        LpExitStatus::Exited(status.code().unwrap_or(-1))
    }
}

#[derive(Clone, Debug, Default)]
pub struct SystemLpCommandRunner {
    #[cfg(test)]
    program: Option<PathBuf>,
}

impl SystemLpCommandRunner {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub(crate) fn with_program_for_test(program: PathBuf) -> Self {
        Self {
            program: Some(program),
        }
    }

    pub(super) fn program_path(&self) -> PathBuf {
        #[cfg(test)]
        if let Some(program) = self.program.as_ref() {
            return program.clone();
        }
        PathBuf::from("/usr/bin/lp")
    }
}

impl LpCommandRunner for SystemLpCommandRunner {
    fn run(&self, invocation: &LpInvocation, cancel: &CancelFlag) -> LpRunOutcome {
        run_system(self, invocation, cancel)
    }
}

pub(super) fn map_run_outcome(
    outcome: LpRunOutcome,
    cleanup: PrintTempCleanup,
) -> PrintServiceOutcome {
    match outcome {
        LpRunOutcome::Exited {
            status,
            stdout,
            stdout_truncated,
            ..
        } => match status {
            LpExitStatus::Exited(0) => {
                let job_id = if stdout_truncated || stdout.len() > MAX_LP_OUTPUT_BYTES {
                    None
                } else {
                    PrintJobId::parse(&stdout)
                };
                PrintServiceOutcome::Submitted { job_id, cleanup }
            }
            LpExitStatus::Exited(exit_code) => PrintServiceOutcome::Failed {
                stage: PrintServiceStage::Submit,
                reason: PrintServiceFailure::ServiceRejected { exit_code },
                cleanup,
            },
            LpExitStatus::Signaled(signal) => PrintServiceOutcome::Failed {
                stage: PrintServiceStage::Submit,
                reason: PrintServiceFailure::ServiceTerminatedBySignal { signal },
                cleanup,
            },
        },
        LpRunOutcome::SpawnFailed { unavailable: true } => PrintServiceOutcome::Failed {
            stage: PrintServiceStage::StartService,
            reason: PrintServiceFailure::ServiceUnavailable,
            cleanup,
        },
        LpRunOutcome::SpawnFailed { unavailable: false } => PrintServiceOutcome::Failed {
            stage: PrintServiceStage::StartService,
            reason: PrintServiceFailure::ServiceLaunchFailed,
            cleanup,
        },
        LpRunOutcome::CancelledBeforeStart => PrintServiceOutcome::Cancelled { cleanup },
        LpRunOutcome::CancelledAfterStart => PrintServiceOutcome::SubmissionUnknown {
            reason: crate::print_service::PrintUnknownReason::CancelledAfterSpawn,
            cleanup,
        },
        LpRunOutcome::TimedOut => PrintServiceOutcome::SubmissionUnknown {
            reason: crate::print_service::PrintUnknownReason::TimedOut,
            cleanup,
        },
        LpRunOutcome::ReapUnconfirmed => PrintServiceOutcome::SubmissionUnknown {
            reason: crate::print_service::PrintUnknownReason::ReapUnconfirmed,
            cleanup,
        },
    }
}

impl<R: LpCommandRunner> fmt::Debug for LinuxLpPrintService<R> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LinuxLpPrintService")
            .field("runner", &"<redacted>")
            .field("temp_base", &"<redacted>")
            .finish()
    }
}
