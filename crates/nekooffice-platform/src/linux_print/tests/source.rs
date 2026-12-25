use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Command;

use nekooffice_storage::selected_file::CancelFlag;

use super::*;
use crate::linux_print::source::{CopyFailure, copy_bounded, copy_source};
use crate::linux_print::test_hooks::TestHooks;
use crate::print_service::{
    MAX_PRINT_PDF_BYTES, PrintServiceFailure, PrintServiceOutcome, PrintServicePort,
    PrintServiceStage, PrintTempCleanup,
};

fn failure(
    outcome: PrintServiceOutcome,
) -> (PrintServiceStage, PrintServiceFailure, PrintTempCleanup) {
    match outcome {
        PrintServiceOutcome::Failed {
            stage,
            reason,
            cleanup,
        } => (stage, reason, cleanup),
        other => panic!("expected failure, got {other:?}"),
    }
}

#[test]
fn source_missing_directory_symlink_device_fifo_and_too_large() {
    let dir = TestDir::new("source-kinds");
    let base = dir.path();
    let missing = base.join("missing.pdf");
    let outcome = service(FakeRunner::one(success_outcome()), base)
        .print_pdf(&request(&missing), &CancelFlag::new());
    let (stage, reason, cleanup) = failure(outcome);
    assert_eq!(stage, PrintServiceStage::ValidateSource);
    assert_eq!(reason, PrintServiceFailure::SourceMissing);
    assert_eq!(cleanup, PrintTempCleanup::NotNeeded);

    let directory = base.to_path_buf();
    let (stage, reason, _) = failure(
        service(FakeRunner::one(success_outcome()), base)
            .print_pdf(&request(&directory), &CancelFlag::new()),
    );
    assert_eq!(stage, PrintServiceStage::ValidateSource);
    assert_eq!(reason, PrintServiceFailure::SourceNotRegular);

    let target = write_source(base, "target.pdf", b"target");
    let link = base.join("link.pdf");
    symlink(&target, &link).expect("symlink");
    let (_, reason, _) = failure(
        service(FakeRunner::one(success_outcome()), base)
            .print_pdf(&request(&link), &CancelFlag::new()),
    );
    assert_eq!(reason, PrintServiceFailure::SourceNotRegular);

    let device = Path::new("/dev/null");
    if device.exists() {
        let (_, reason, _) = failure(
            service(FakeRunner::one(success_outcome()), base)
                .print_pdf(&request(device), &CancelFlag::new()),
        );
        assert_eq!(reason, PrintServiceFailure::SourceNotRegular);
    }

    let fifo = base.join("fifo.pdf");
    let status = Command::new("mkfifo").arg(&fifo).status().expect("mkfifo");
    assert!(status.success());
    let (_, reason, _) = failure(
        service(FakeRunner::one(success_outcome()), base)
            .print_pdf(&request(&fifo), &CancelFlag::new()),
    );
    assert_eq!(reason, PrintServiceFailure::SourceNotRegular);

    let large = base.join("large.pdf");
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&large)
        .unwrap();
    file.set_len(MAX_PRINT_PDF_BYTES + 1).unwrap();
    let (_, reason, _) = failure(
        service(FakeRunner::one(success_outcome()), base)
            .print_pdf(&request(&large), &CancelFlag::new()),
    );
    assert_eq!(
        reason,
        PrintServiceFailure::SourceTooLarge {
            actual: MAX_PRINT_PDF_BYTES + 1,
            limit: MAX_PRINT_PDF_BYTES
        }
    );
}

#[test]
fn source_unreadable_is_reported_when_not_root() {
    if crate::linux_print::temp_base::current_euid() == 0 {
        return;
    }
    let dir = TestDir::new("source-unreadable");
    let base = dir.path();
    let path = write_source(base, "secret.pdf", b"secret");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let outcome = service(FakeRunner::one(success_outcome()), base)
        .print_pdf(&request(&path), &CancelFlag::new());
    let (stage, reason, cleanup) = failure(outcome);
    assert_eq!(stage, PrintServiceStage::ValidateSource);
    assert_eq!(reason, PrintServiceFailure::SourceUnreadable);
    assert_eq!(cleanup, PrintTempCleanup::NotNeeded);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
fn leaf_symlink_race_keeps_the_opened_fd() {
    let dir = TestDir::new("source-race");
    let base = dir.path();
    let source = write_source(base, "source.pdf", b"original");
    let replacement = write_source(base, "replacement.pdf", b"replacement");
    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner.clone(), base);
    let source_for_hook = source.clone();
    let replacement_for_hook = replacement.clone();
    svc.hooks.after_source_open = Some(Box::new(move || {
        fs::remove_file(&source_for_hook).expect("remove source");
        symlink(&replacement_for_hook, &source_for_hook).expect("replace with symlink");
    }));
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert!(matches!(outcome, PrintServiceOutcome::Submitted { .. }));
    assert_eq!(runner.captured(), vec![b"original".to_vec()]);
    assert_eq!(fs::read(&replacement).unwrap(), b"replacement");
}

struct PatternReader {
    remaining: usize,
}

impl Read for PatternReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 {
            return Ok(0);
        }
        let count = self.remaining.min(buffer.len());
        buffer[..count].fill(b'x');
        self.remaining -= count;
        Ok(count)
    }
}

struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("synthetic write failure"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn copy_bounded_growth_read_failure_write_failure_and_cancel() {
    let cancel = CancelFlag::new();
    let hooks = TestHooks::default();
    let mut reader = PatternReader {
        remaining: MAX_PRINT_PDF_BYTES as usize + 1,
    };
    let mut sink = io::sink();
    assert!(matches!(
        copy_bounded(&mut reader, &mut sink, &cancel, &hooks),
        Err(CopyFailure::TooLarge { .. })
    ));

    let mut failing_reader = ErrReader;
    let mut sink = io::sink();
    assert_eq!(
        copy_bounded(&mut failing_reader, &mut sink, &cancel, &hooks),
        Err(CopyFailure::Read)
    );

    let mut reader = PatternReader { remaining: 4 };
    let mut writer = FailingWriter;
    assert_eq!(
        copy_bounded(&mut reader, &mut writer, &cancel, &hooks),
        Err(CopyFailure::Write)
    );

    let cancel = CancelFlag::new();
    let hooks = TestHooks {
        cancel_after_first_chunk: Some(cancel.clone()),
        ..TestHooks::default()
    };
    let mut reader = PatternReader { remaining: 20_000 };
    let mut sink = io::sink();
    assert_eq!(
        copy_bounded(&mut reader, &mut sink, &cancel, &hooks),
        Err(CopyFailure::Cancelled)
    );
}

struct ErrReader;

impl Read for ErrReader {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("synthetic read failure"))
    }
}

#[test]
fn copy_source_final_fstat_rejects_growth() {
    let dir = TestDir::new("source-growth");
    let base = dir.path();
    let source_path = write_source(base, "source.pdf", b"small");
    let mut source = File::open(&source_path).unwrap();
    let temp_path = base.join("temp.pdf");
    let mut temp = File::create(&temp_path).unwrap();
    let source_for_hook = source_path.clone();
    let hooks = TestHooks {
        after_copy: Some(Box::new(move || {
            let file = OpenOptions::new()
                .write(true)
                .open(source_for_hook.clone())
                .unwrap();
            file.set_len(MAX_PRINT_PDF_BYTES + 1).unwrap();
        })),
        ..TestHooks::default()
    };
    let result = copy_source(&mut source, &mut temp, &CancelFlag::new(), &hooks);
    assert!(matches!(result, Err(CopyFailure::TooLarge { .. })));
}

#[test]
fn copy_failure_mappings_and_cleanup() {
    let dir = TestDir::new("copy-failures");
    let base = dir.path();
    let bytes = vec![b'a'; 20_000];
    let source = write_source(base, "source.pdf", &bytes);

    let mut svc = service(FakeRunner::one(success_outcome()), base);
    svc.hooks.fail_source_read_after_first_chunk = true;
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    let (stage, reason, cleanup) = failure(outcome);
    assert_eq!(stage, PrintServiceStage::CopyToPrivateTemp);
    assert_eq!(reason, PrintServiceFailure::SourceUnreadable);
    assert_eq!(cleanup, PrintTempCleanup::Cleaned);
    assert_source_unchanged(&source, &bytes);

    let mut svc = service(FakeRunner::one(success_outcome()), base);
    svc.hooks.fail_temp_write_after_first_chunk = true;
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    let (stage, reason, cleanup) = failure(outcome);
    assert_eq!(stage, PrintServiceStage::CopyToPrivateTemp);
    assert_eq!(reason, PrintServiceFailure::TempWriteFailed);
    assert_eq!(cleanup, PrintTempCleanup::Cleaned);
    assert_source_unchanged(&source, &bytes);

    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner.clone(), base);
    let cancel = CancelFlag::new();
    svc.hooks.cancel_after_first_chunk = Some(cancel.clone());
    let outcome = svc.print_pdf(&request(&source), &cancel);
    assert_eq!(
        outcome,
        PrintServiceOutcome::Cancelled {
            cleanup: PrintTempCleanup::Cleaned
        }
    );
    assert!(runner.calls().is_empty());
    assert_source_unchanged(&source, &bytes);
}
