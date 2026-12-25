//! Pure `lp` argument construction and invocation/result data types.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, PartialEq, Eq)]
pub struct LpInvocation {
    temp_pdf: PathBuf,
    job_title: Option<String>,
    printer: Option<String>,
    timeout: Duration,
}

impl LpInvocation {
    pub fn temp_pdf(&self) -> &Path {
        &self.temp_pdf
    }

    pub fn job_title(&self) -> Option<&str> {
        self.job_title.as_deref()
    }

    pub fn printer(&self) -> Option<&str> {
        self.printer.as_deref()
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    pub(crate) fn new(
        temp_pdf: PathBuf,
        job_title: Option<String>,
        printer: Option<String>,
        timeout: Duration,
    ) -> Self {
        Self {
            temp_pdf,
            job_title,
            printer,
            timeout,
        }
    }
}

impl fmt::Debug for LpInvocation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LpInvocation")
            .field("temp_pdf", &"<redacted>")
            .field("job_title", &"<redacted>")
            .field("printer", &"<redacted>")
            .field("timeout", &"<redacted>")
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LpExitStatus {
    Exited(i32),
    Signaled(i32),
}

#[derive(Clone, PartialEq, Eq)]
pub enum LpRunOutcome {
    Exited {
        status: LpExitStatus,
        stdout: Vec<u8>,
        stdout_truncated: bool,
        stderr_truncated: bool,
    },
    SpawnFailed {
        unavailable: bool,
    },
    CancelledBeforeStart,
    CancelledAfterStart,
    TimedOut,
    ReapUnconfirmed,
}

impl fmt::Debug for LpRunOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exited {
                status,
                stdout,
                stdout_truncated,
                stderr_truncated,
            } => formatter
                .debug_struct("Exited")
                .field("status", status)
                .field("stdout_len", &stdout.len())
                .field("stdout_truncated", stdout_truncated)
                .field("stderr_truncated", stderr_truncated)
                .finish(),
            Self::SpawnFailed { unavailable } => formatter
                .debug_struct("SpawnFailed")
                .field("unavailable", unavailable)
                .finish(),
            Self::CancelledBeforeStart => formatter.write_str("CancelledBeforeStart"),
            Self::CancelledAfterStart => formatter.write_str("CancelledAfterStart"),
            Self::TimedOut => formatter.write_str("TimedOut"),
            Self::ReapUnconfirmed => formatter.write_str("ReapUnconfirmed"),
        }
    }
}

pub(crate) fn lp_arguments(invocation: &LpInvocation) -> Vec<OsString> {
    let mut arguments = Vec::with_capacity(6);
    if let Some(printer) = invocation.printer() {
        arguments.push(OsString::from("-d"));
        arguments.push(OsString::from(printer));
    }
    if let Some(title) = invocation.job_title() {
        arguments.push(OsString::from("-t"));
        arguments.push(OsString::from(title));
    }
    arguments.push(invocation.temp_pdf().as_os_str().to_os_string());
    arguments
}
