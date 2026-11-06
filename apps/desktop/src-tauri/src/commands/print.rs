//! Printing a generated PDF through CUPS.
//!
//! The app renders the PDF itself (in the window, with pdfmake), so this module
//! is deliberately small: decode the bytes the frontend sent, write them to a
//! private temp file, hand that file to `lp`, and remove it again. `lp` is
//! CUPS's command-line client and prints to the system's default printer.
//!
//! **No shell.** The arguments are built as `Command` arguments, never
//! concatenated into a string, so a file name or printer name can never become
//! a second command. The temp file carries no user-supplied name either.
//!
//! Non-Linux builds answer with an actionable error instead of pretending to
//! print: this app ships for Linux, and a Windows or macOS branch would need a
//! different print API rather than a different command line.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use serde::Serialize;

use crate::storage::temp_files::unique_nonce;

/// The largest PDF the print command accepts, before base64 expansion. The
/// same order of magnitude as the export write's cap: a print job that large
/// is a bug or an abuse, and allocating it unchecked would be the vulnerability.
const MAX_PRINT_BYTES: usize = 200 * 1024 * 1024;

/// What `lp` reported. `job_id` is CUPS's own id when its output named one;
/// `message` is what it said, kept for the case where a future CUPS prints
/// without the `request id is …` line.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct PrintJob {
    pub job_id: Option<String>,
    pub message: String,
}

/// The argument vector for `lp`: the temp PDF and nothing else, so CUPS uses
/// the default destination. Kept as a function so a test can assert that a
/// path containing spaces stays ONE argument.
pub fn lp_arguments(pdf: &Path) -> Vec<OsString> {
    vec![pdf.as_os_str().to_os_string()]
}

/// CUPS announces a job as `request id is Printer-123 (1 file(s))`. The id is
/// the first token after that prefix, which is what the caller shows the user
/// and what a later `cancel` would be given.
pub fn parse_job_id(stdout: &str) -> Option<String> {
    let rest = stdout.split("request id is ").nth(1)?;
    let id = rest.split_whitespace().next()?;
    (!id.is_empty()).then(|| id.to_string())
}

/// The refusal a non-Linux build gives. A sentence a user can act on, not a
/// `todo!()`: Save PDF still works, and the file can be printed elsewhere.
pub fn unsupported_platform_error(os: &str) -> String {
    format!(
        "printing a PDF is only implemented on Linux in this build (running on {os}); \
         use Save PDF and print the file from another application"
    )
}

fn decode_pdf_payload(base64: &str) -> Result<Vec<u8>, String> {
    let encoded_limit = MAX_PRINT_BYTES.div_ceil(3) * 4;
    if base64.len() > encoded_limit {
        return Err(format!(
            "PDF is larger than the {} MB print limit",
            MAX_PRINT_BYTES / (1024 * 1024)
        ));
    }
    let bytes = BASE64_STANDARD
        .decode(base64.trim())
        .map_err(|e| format!("PDF data is not valid base64: {e}"))?;
    if bytes.len() > MAX_PRINT_BYTES {
        return Err(format!(
            "PDF is larger than the {} MB print limit",
            MAX_PRINT_BYTES / (1024 * 1024)
        ));
    }
    Ok(bytes)
}

#[cfg(target_os = "linux")]
fn write_temp_pdf(bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir();
    let path = dir.join(format!("nekowite-print-{}.pdf", unique_nonce()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| format!("could not create the temporary PDF {}: {e}", path.display()))?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written {
        let _ = std::fs::remove_file(&path);
        return Err(format!(
            "could not write the temporary PDF {}: {e}",
            path.display()
        ));
    }
    Ok(path)
}

#[cfg(target_os = "linux")]
fn run_lp(pdf: &Path) -> Result<PrintJob, String> {
    let output = Command::new("lp")
        .args(lp_arguments(pdf))
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "printing needs CUPS, but the `lp` command was not found. \
                 Install CUPS (or print from another application after Save PDF)."
                    .to_string()
            } else {
                format!("could not run `lp`: {e}")
            }
        })?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let reason = if stderr.is_empty() { stdout } else { stderr };
        return Err(format!("the printer refused the job: {reason}"));
    }
    Ok(PrintJob {
        job_id: parse_job_id(&stdout),
        message: stdout,
    })
}

/// Print `base64` (a PDF) on the default CUPS printer.
///
/// The temp file is removed on every path, including a failed `lp`: leaving a
/// copy of a document in `/tmp` after a failed print is both litter and a
/// privacy leak.
#[cfg(target_os = "linux")]
#[tauri::command(rename_all = "snake_case")]
pub async fn print_pdf(base64: String) -> Result<PrintJob, String> {
    let bytes = decode_pdf_payload(&base64)?;
    let path = write_temp_pdf(&bytes)?;
    let result = run_lp(&path);
    let _ = std::fs::remove_file(&path);
    result
}

/// Non-Linux builds have no CUPS `lp`; answer with the action that still works.
#[cfg(not(target_os = "linux"))]
#[tauri::command(rename_all = "snake_case")]
pub async fn print_pdf(base64: String) -> Result<PrintJob, String> {
    let _ = base64;
    Err(unsupported_platform_error(std::env::consts::OS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_id_is_read_from_the_cups_line() {
        assert_eq!(
            parse_job_id("request id is Office-42 (1 file(s))"),
            Some("Office-42".to_string())
        );
        assert_eq!(
            parse_job_id("request id is printer-1-42 (1 file(s))"),
            Some("printer-1-42".to_string())
        );
        assert_eq!(
            parse_job_id("lp: Error - no default destination available."),
            None
        );
    }

    #[test]
    fn a_path_with_spaces_is_one_argument() {
        let args = lp_arguments(Path::new("/tmp/two words.pdf"));
        assert_eq!(args, vec![OsString::from("/tmp/two words.pdf")]);
        assert_eq!(args.len(), 1);
    }

    #[test]
    fn the_non_linux_message_names_the_working_alternative() {
        let message = unsupported_platform_error("windows");
        assert!(message.contains("only implemented on Linux"));
        assert!(message.contains("Save PDF"));
    }
}
