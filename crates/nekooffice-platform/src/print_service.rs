//! OS-neutral NKO-119 print-service seam.
//!
//! This module only describes the request/result contract for handing an
//! already-exported PDF copy to a platform print service. It never renders,
//! parses, renames or deletes the exported copy. Product wiring (NKO-125) and
//! native print dialogs remain outside this crate.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nekooffice_storage::selected_file::CancelFlag;

pub const MAX_PRINT_PDF_BYTES: u64 = 200 * 1024 * 1024;
pub const MAX_PRINT_JOB_TITLE_BYTES: usize = 256;
pub const MAX_PRINT_PRINTER_NAME_BYTES: usize = 128;
pub const MAX_PRINT_JOB_ID_BYTES: usize = 128;
pub const MAX_LP_OUTPUT_BYTES: usize = 64 * 1024;
pub const LP_SUBMIT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintRequestError {
    SourcePathEmpty,
    SourcePathNotAbsolute,
    SourcePathContainsNul,
    JobTitleEmpty,
    JobTitleTooLong { len: usize, limit: usize },
    JobTitleControlCharacter,
    PrinterNameEmpty,
    PrinterNameTooLong { len: usize, limit: usize },
    PrinterNameControlCharacter,
}

impl fmt::Display for PrintRequestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for PrintRequestError {}

#[derive(Clone, PartialEq, Eq)]
pub struct PrintServiceRequest {
    exported_pdf: PathBuf,
    job_title: Option<String>,
    printer: Option<String>,
}

impl PrintServiceRequest {
    pub fn new(
        exported_pdf: PathBuf,
        job_title: Option<&str>,
        printer: Option<&str>,
    ) -> Result<Self, PrintRequestError> {
        if exported_pdf.as_os_str().is_empty() {
            return Err(PrintRequestError::SourcePathEmpty);
        }
        if !exported_pdf.is_absolute() {
            return Err(PrintRequestError::SourcePathNotAbsolute);
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            if exported_pdf.as_os_str().as_bytes().contains(&0) {
                return Err(PrintRequestError::SourcePathContainsNul);
            }
        }
        let job_title = validate_text(
            job_title,
            MAX_PRINT_JOB_TITLE_BYTES,
            PrintRequestError::JobTitleEmpty,
            |len, limit| PrintRequestError::JobTitleTooLong { len, limit },
            PrintRequestError::JobTitleControlCharacter,
        )?;
        let printer = validate_text(
            printer,
            MAX_PRINT_PRINTER_NAME_BYTES,
            PrintRequestError::PrinterNameEmpty,
            |len, limit| PrintRequestError::PrinterNameTooLong { len, limit },
            PrintRequestError::PrinterNameControlCharacter,
        )?;
        Ok(Self {
            exported_pdf,
            job_title,
            printer,
        })
    }

    pub fn exported_pdf(&self) -> &Path {
        &self.exported_pdf
    }

    pub fn job_title(&self) -> Option<&str> {
        self.job_title.as_deref()
    }

    pub fn printer(&self) -> Option<&str> {
        self.printer.as_deref()
    }
}

impl fmt::Debug for PrintServiceRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PrintServiceRequest")
            .field("exported_pdf", &"<redacted>")
            .field("job_title", &"<redacted>")
            .field("printer", &"<redacted>")
            .finish()
    }
}

fn validate_text(
    value: Option<&str>,
    limit: usize,
    empty: PrintRequestError,
    too_long: fn(usize, usize) -> PrintRequestError,
    control: PrintRequestError,
) -> Result<Option<String>, PrintRequestError> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_empty() {
        return Err(empty);
    }
    if value.len() > limit {
        return Err(too_long(value.len(), limit));
    }
    if value.chars().any(is_control) {
        return Err(control);
    }
    Ok(Some(value.to_owned()))
}

fn is_control(character: char) -> bool {
    matches!(character, '\u{0000}'..='\u{001F}' | '\u{007F}' | '\u{0080}'..='\u{009F}')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintTempCleanup {
    NotNeeded,
    Cleaned,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintServiceStage {
    ValidateSource,
    CopyToPrivateTemp,
    StartService,
    Submit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintServiceFailure {
    SourceMissing,
    SourceNotRegular,
    SourceTooLarge { actual: u64, limit: u64 },
    SourceUnreadable,
    TempUnavailable,
    TempWriteFailed,
    ServiceUnavailable,
    ServiceLaunchFailed,
    ServiceRejected { exit_code: i32 },
    ServiceTerminatedBySignal { signal: i32 },
}

impl fmt::Display for PrintServiceFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for PrintServiceFailure {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintUnknownReason {
    CancelledAfterSpawn,
    TimedOut,
    ReapUnconfirmed,
}

#[derive(Clone, PartialEq, Eq)]
pub struct PrintJobId(String);

impl PrintJobId {
    pub fn parse(stdout: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(stdout).ok()?;
        let line = if let Some(stripped) = text.strip_suffix("\r\n") {
            stripped
        } else if let Some(stripped) = text.strip_suffix('\n') {
            stripped
        } else {
            text
        };
        if line.contains('\r') || line.contains('\n') {
            return None;
        }
        let id = line
            .strip_prefix("request id is ")?
            .strip_suffix(" (1 file(s))")?;
        if id.is_empty() || id.len() > MAX_PRINT_JOB_ID_BYTES {
            return None;
        }
        if !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        {
            return None;
        }
        Some(Self(id.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PrintJobId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "PrintJobId(<redacted>)")
    }
}

impl fmt::Display for PrintJobId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintServiceOutcome {
    Submitted {
        job_id: Option<PrintJobId>,
        cleanup: PrintTempCleanup,
    },
    Cancelled {
        cleanup: PrintTempCleanup,
    },
    SubmissionUnknown {
        reason: PrintUnknownReason,
        cleanup: PrintTempCleanup,
    },
    Failed {
        stage: PrintServiceStage,
        reason: PrintServiceFailure,
        cleanup: PrintTempCleanup,
    },
}

impl fmt::Display for PrintServiceOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Submitted { cleanup, .. } => write!(formatter, "Submitted(cleanup={cleanup:?})"),
            Self::Cancelled { cleanup } => write!(formatter, "Cancelled(cleanup={cleanup:?})"),
            Self::SubmissionUnknown { reason, cleanup } => {
                write!(
                    formatter,
                    "SubmissionUnknown({reason:?}, cleanup={cleanup:?})"
                )
            }
            Self::Failed {
                stage,
                reason,
                cleanup,
            } => write!(
                formatter,
                "Failed({stage:?}: {reason:?}, cleanup={cleanup:?})"
            ),
        }
    }
}

pub trait PrintServicePort: Send + Sync {
    fn print_pdf(&self, request: &PrintServiceRequest, cancel: &CancelFlag) -> PrintServiceOutcome;
}
