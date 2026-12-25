use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use nekooffice_storage::selected_file::CancelFlag;

use super::*;
use crate::print_service::{
    LP_SUBMIT_TIMEOUT, MAX_LP_OUTPUT_BYTES, MAX_PRINT_JOB_ID_BYTES, MAX_PRINT_JOB_TITLE_BYTES,
    MAX_PRINT_PDF_BYTES, MAX_PRINT_PRINTER_NAME_BYTES, PrintJobId, PrintRequestError,
    PrintServiceFailure, PrintServiceOutcome, PrintServicePort, PrintServiceRequest,
    PrintServiceStage, PrintTempCleanup, PrintUnknownReason,
};

fn job_outcome(status: LpExitStatus, stdout: Vec<u8>) -> LpRunOutcome {
    LpRunOutcome::Exited {
        status,
        stdout,
        stdout_truncated: false,
        stderr_truncated: false,
    }
}

#[test]
fn outcome_mapping_and_cleanup_table() {
    let dir = TestDir::new("outcome-table");
    let base = dir.path();
    let bytes = b"pdf bytes";
    let source = write_source(base, "source.pdf", bytes);
    let job = PrintJobId::parse(b"request id is Job-1 (1 file(s))\n").unwrap();
    let cases = vec![
        (
            job_outcome(
                LpExitStatus::Exited(0),
                b"request id is Job-1 (1 file(s))\n".to_vec(),
            ),
            PrintServiceOutcome::Submitted {
                job_id: Some(job.clone()),
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            job_outcome(LpExitStatus::Exited(0), Vec::new()),
            PrintServiceOutcome::Submitted {
                job_id: None,
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            LpRunOutcome::Exited {
                status: LpExitStatus::Exited(0),
                stdout: b"request id is Job-1 (1 file(s))\n".to_vec(),
                stdout_truncated: true,
                stderr_truncated: false,
            },
            PrintServiceOutcome::Submitted {
                job_id: None,
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            LpRunOutcome::Exited {
                status: LpExitStatus::Exited(0),
                stdout: vec![b'x'; MAX_LP_OUTPUT_BYTES + 1],
                stdout_truncated: false,
                stderr_truncated: false,
            },
            PrintServiceOutcome::Submitted {
                job_id: None,
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            job_outcome(
                LpExitStatus::Exited(0),
                b"request id is \xff (1 file(s))\n".to_vec(),
            ),
            PrintServiceOutcome::Submitted {
                job_id: None,
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            job_outcome(LpExitStatus::Exited(7), Vec::new()),
            PrintServiceOutcome::Failed {
                stage: PrintServiceStage::Submit,
                reason: PrintServiceFailure::ServiceRejected { exit_code: 7 },
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            job_outcome(LpExitStatus::Signaled(15), Vec::new()),
            PrintServiceOutcome::Failed {
                stage: PrintServiceStage::Submit,
                reason: PrintServiceFailure::ServiceTerminatedBySignal { signal: 15 },
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            LpRunOutcome::SpawnFailed { unavailable: true },
            PrintServiceOutcome::Failed {
                stage: PrintServiceStage::StartService,
                reason: PrintServiceFailure::ServiceUnavailable,
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            LpRunOutcome::SpawnFailed { unavailable: false },
            PrintServiceOutcome::Failed {
                stage: PrintServiceStage::StartService,
                reason: PrintServiceFailure::ServiceLaunchFailed,
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            LpRunOutcome::CancelledBeforeStart,
            PrintServiceOutcome::Cancelled {
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            LpRunOutcome::CancelledAfterStart,
            PrintServiceOutcome::SubmissionUnknown {
                reason: PrintUnknownReason::CancelledAfterSpawn,
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            LpRunOutcome::TimedOut,
            PrintServiceOutcome::SubmissionUnknown {
                reason: PrintUnknownReason::TimedOut,
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
        (
            LpRunOutcome::ReapUnconfirmed,
            PrintServiceOutcome::SubmissionUnknown {
                reason: PrintUnknownReason::ReapUnconfirmed,
                cleanup: PrintTempCleanup::Cleaned,
            },
        ),
    ];
    for (runner_outcome, expected) in cases {
        let svc = service(FakeRunner::one(runner_outcome), base);
        let actual = svc.print_pdf(&request(&source), &CancelFlag::new());
        assert_eq!(actual, expected);
        assert_source_unchanged(&source, bytes);
    }
}

#[test]
fn timeout_constant_retry_and_stale_cancel() {
    let dir = TestDir::new("outcome-retry");
    let base = dir.path();
    let source = write_source(base, "source.pdf", b"data");
    let runner = FakeRunner::new([
        LpRunOutcome::SpawnFailed { unavailable: true },
        success_outcome(),
    ]);
    let svc = service(runner.clone(), base);
    let first = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert!(matches!(first, PrintServiceOutcome::Failed { .. }));
    let first_snapshot = first.clone();
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(first, first_snapshot);
    let second = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert!(matches!(second, PrintServiceOutcome::Submitted { .. }));
    let calls = runner.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|call| call.timeout() == LP_SUBMIT_TIMEOUT));
    assert_source_unchanged(&source, b"data");
    assert!(matches!(
        svc.print_pdf(&request(&source), &cancel),
        PrintServiceOutcome::Cancelled {
            cleanup: PrintTempCleanup::NotNeeded
        }
    ));
}

#[test]
fn request_validation_byte_lengths_control_chars_and_paths() {
    let valid = PathBuf::from("/tmp/valid.pdf");
    assert!(PrintServiceRequest::new(valid.clone(), None, None).is_ok());
    assert_eq!(
        PrintServiceRequest::new(PathBuf::new(), None, None).unwrap_err(),
        PrintRequestError::SourcePathEmpty
    );
    assert_eq!(
        PrintServiceRequest::new(PathBuf::from("relative.pdf"), None, None).unwrap_err(),
        PrintRequestError::SourcePathNotAbsolute
    );
    let nul = PathBuf::from(OsString::from_vec(b"/tmp/bad\0path.pdf".to_vec()));
    assert_eq!(
        PrintServiceRequest::new(nul, None, None).unwrap_err(),
        PrintRequestError::SourcePathContainsNul
    );
    assert_eq!(
        PrintServiceRequest::new(valid.clone(), Some(""), None).unwrap_err(),
        PrintRequestError::JobTitleEmpty
    );
    assert_eq!(
        PrintServiceRequest::new(valid.clone(), Some("\u{0000}"), None).unwrap_err(),
        PrintRequestError::JobTitleControlCharacter
    );
    assert_eq!(
        PrintServiceRequest::new(valid.clone(), Some("x\u{007f}"), None).unwrap_err(),
        PrintRequestError::JobTitleControlCharacter
    );
    assert_eq!(
        PrintServiceRequest::new(valid.clone(), Some("x\u{0085}"), None).unwrap_err(),
        PrintRequestError::JobTitleControlCharacter
    );
    let long_title = "é".repeat((MAX_PRINT_JOB_TITLE_BYTES / 2) + 1);
    let title_error = PrintServiceRequest::new(valid.clone(), Some(&long_title), None).unwrap_err();
    assert_eq!(
        title_error,
        PrintRequestError::JobTitleTooLong {
            len: long_title.len(),
            limit: MAX_PRINT_JOB_TITLE_BYTES
        }
    );
    assert_eq!(
        PrintServiceRequest::new(valid.clone(), None, Some("")).unwrap_err(),
        PrintRequestError::PrinterNameEmpty
    );
    let long_printer = "p".repeat(MAX_PRINT_PRINTER_NAME_BYTES + 1);
    assert_eq!(
        PrintServiceRequest::new(valid.clone(), None, Some(&long_printer)).unwrap_err(),
        PrintRequestError::PrinterNameTooLong {
            len: long_printer.len(),
            limit: MAX_PRINT_PRINTER_NAME_BYTES
        }
    );
    assert_eq!(
        PrintServiceRequest::new(valid.clone(), None, Some("p\u{0000}")).unwrap_err(),
        PrintRequestError::PrinterNameControlCharacter
    );
    assert_eq!(
        PrintServiceRequest::new(valid, None, Some("p\u{0085}")).unwrap_err(),
        PrintRequestError::PrinterNameControlCharacter
    );
}

#[test]
fn job_id_parse_is_strict() {
    assert_eq!(
        PrintJobId::parse(b"request id is Office-42 (1 file(s))\n")
            .unwrap()
            .as_str(),
        "Office-42"
    );
    assert!(PrintJobId::parse(b"request id is Office-42 (1 file(s))\r\n").is_some());
    assert!(PrintJobId::parse(b"request id is Office-42 (1 file(s))").is_some());
    assert!(PrintJobId::parse(b" request id is Office-42 (1 file(s))").is_none());
    assert!(PrintJobId::parse(b"request id is Office-42 (1 file(s)) \n").is_none());
    assert!(PrintJobId::parse(b"x request id is Office-42 (1 file(s))").is_none());
    assert!(PrintJobId::parse(b"request id is Office-42 (2 file(s))").is_none());
    assert!(PrintJobId::parse(b"request id is Office-42 (1 file(s))\nextra").is_none());
    assert!(PrintJobId::parse(b"request id is Office-42 (1 file(s))").is_some());
    assert!(PrintJobId::parse(b"request id is  (1 file(s))").is_none());
    assert!(PrintJobId::parse(b"request id is Bad/Job (1 file(s))").is_none());
    assert!(PrintJobId::parse(b"request id is Bad Job (1 file(s))").is_none());
    assert!(PrintJobId::parse(b"request id is \xff\xfe (1 file(s))").is_none());
    assert!(PrintJobId::parse(b"request id is Cut-01 (1 file(s)").is_none());
    let max_id = format!(
        "request id is {} (1 file(s))\n",
        "a".repeat(MAX_PRINT_JOB_ID_BYTES)
    );
    assert!(PrintJobId::parse(max_id.as_bytes()).is_some());
    let too_long = format!(
        "request id is {} (1 file(s))\n",
        "a".repeat(MAX_PRINT_JOB_ID_BYTES + 1)
    );
    assert!(PrintJobId::parse(too_long.as_bytes()).is_none());
}

#[test]
fn debug_and_display_redaction() {
    let dir = TestDir::new("outcome-redact");
    let base = dir.path();
    let source = write_source(base, "secret-source-token.pdf", b"data");
    let request = PrintServiceRequest::new(
        source.clone(),
        Some("secret-title-token"),
        Some("secret-printer-token"),
    )
    .unwrap();
    let runner = FakeRunner::one(job_outcome(
        LpExitStatus::Exited(0),
        b"request id is secret-job-token (1 file(s))\n".to_vec(),
    ));
    let svc = service(runner.clone(), base);
    let outcome = svc.print_pdf(&request, &CancelFlag::new());
    let mut calls = runner.calls();
    let invocation = calls.remove(0);
    let run_outcome = job_outcome(LpExitStatus::Exited(0), b"secret-stdout-token".to_vec());
    let failure = PrintServiceFailure::SourceTooLarge {
        actual: MAX_PRINT_PDF_BYTES + 1,
        limit: MAX_PRINT_PDF_BYTES,
    };
    let request_error =
        PrintServiceRequest::new(PathBuf::from("secret-source-token.pdf"), None, None).unwrap_err();
    let texts = [
        format!("{:?}", request),
        format!("{:?}", invocation),
        format!("{:?}", run_outcome),
        format!("{:?}", outcome),
        format!("{}", outcome),
        format!("{:?}", failure),
        format!("{}", failure),
        format!("{:?}", request_error),
        format!("{}", request_error),
    ];
    for text in texts {
        for token in [
            "secret-source-token",
            "secret-title-token",
            "secret-printer-token",
            "secret-stdout-token",
            "secret-job-token",
        ] {
            assert!(!text.contains(token), "leaked {token} in {text}");
        }
    }
}

#[test]
fn source_too_large_and_temp_errors_keep_payloads() {
    let dir = TestDir::new("outcome-payloads");
    let base = dir.path();
    let source = write_source(base, "source.pdf", b"data");
    let svc = service(FakeRunner::one(success_outcome()), base);
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert!(matches!(outcome, PrintServiceOutcome::Submitted { .. }));
    let large = base.join("large.pdf");
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&large)
        .unwrap();
    file.set_len(MAX_PRINT_PDF_BYTES + 5).unwrap();
    let outcome = svc.print_pdf(&request(&large), &CancelFlag::new());
    assert_eq!(
        outcome,
        PrintServiceOutcome::Failed {
            stage: PrintServiceStage::ValidateSource,
            reason: PrintServiceFailure::SourceTooLarge {
                actual: MAX_PRINT_PDF_BYTES + 5,
                limit: MAX_PRINT_PDF_BYTES
            },
            cleanup: PrintTempCleanup::NotNeeded,
        }
    );
}
