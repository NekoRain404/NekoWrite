//! Single-fd source opening and bounded copy for the Linux print adapter.
//!
//! The source is opened once and every check and read uses that same fd. The
//! opening flags avoid following a leaf symlink and avoid blocking on a FIFO
//! or terminal device, so non-regular paths fail closed instead of hanging.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use nekooffice_storage::selected_file::CancelFlag;
use rustix::fs::{FileType, Mode, OFlags, fstat, open};
use rustix::io::Errno;

use crate::linux_print::TestHooks;
use crate::print_service::{
    MAX_PRINT_PDF_BYTES, PrintServiceFailure, PrintServiceOutcome, PrintServiceStage,
    PrintTempCleanup,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SourceFailure {
    Missing,
    NotRegular,
    TooLarge { actual: u64 },
    Unreadable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CopyFailure {
    Cancelled,
    Read,
    Write,
    TooLarge { actual: u64 },
}

pub(super) fn open_source(path: &Path, hooks: &TestHooks) -> Result<File, SourceFailure> {
    #[cfg(not(test))]
    let _ = hooks;
    let fd = open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
        Mode::empty(),
    )
    .map_err(map_open_error)?;
    #[cfg(test)]
    hooks.after_source_open();
    let file = File::from(fd);
    let stat = fstat(&file).map_err(|_| SourceFailure::Unreadable)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(SourceFailure::NotRegular);
    }
    let size = u64::try_from(stat.st_size).map_err(|_| SourceFailure::Unreadable)?;
    if size > MAX_PRINT_PDF_BYTES {
        return Err(SourceFailure::TooLarge { actual: size });
    }
    Ok(file)
}

fn map_open_error(error: Errno) -> SourceFailure {
    match error {
        Errno::NOENT | Errno::NOTDIR => SourceFailure::Missing,
        Errno::LOOP | Errno::ISDIR => SourceFailure::NotRegular,
        _ => SourceFailure::Unreadable,
    }
}

pub(super) fn copy_source(
    source: &mut File,
    temp: &mut File,
    cancel: &CancelFlag,
    hooks: &TestHooks,
) -> Result<(), CopyFailure> {
    copy_bounded(source, temp, cancel, hooks)?;
    #[cfg(test)]
    hooks.after_copy();
    let stat = fstat(&*source).map_err(|_| CopyFailure::Read)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(CopyFailure::Read);
    }
    let size = u64::try_from(stat.st_size).map_err(|_| CopyFailure::Read)?;
    if size > MAX_PRINT_PDF_BYTES {
        return Err(CopyFailure::TooLarge { actual: size });
    }
    Ok(())
}

pub(super) fn copy_bounded<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    cancel: &CancelFlag,
    hooks: &TestHooks,
) -> Result<(), CopyFailure> {
    #[cfg(not(test))]
    let _ = hooks;
    let mut buffer = [0_u8; 8192];
    let mut copied = 0_u64;
    #[cfg(test)]
    let mut first_chunk = true;
    loop {
        if cancel.is_cancelled() {
            return Err(CopyFailure::Cancelled);
        }
        let read = reader.read(&mut buffer).map_err(|_| CopyFailure::Read)?;
        if read == 0 {
            break;
        }
        let total = copied.saturating_add(read as u64);
        if total > MAX_PRINT_PDF_BYTES {
            return Err(CopyFailure::TooLarge { actual: total });
        }
        #[cfg(test)]
        if !first_chunk && hooks.fail_source_read_after_first_chunk {
            return Err(CopyFailure::Read);
        }
        write_all(writer, &buffer[..read]).map_err(|_| CopyFailure::Write)?;
        copied = total;
        #[cfg(test)]
        if !first_chunk && hooks.fail_temp_write_after_first_chunk {
            return Err(CopyFailure::Write);
        }
        #[cfg(test)]
        {
            if first_chunk {
                hooks.after_copy_chunk();
            }
            first_chunk = false;
        }
    }
    Ok(())
}

fn write_all<W: Write>(writer: &mut W, mut bytes: &[u8]) -> std::io::Result<()> {
    while !bytes.is_empty() {
        let written = writer.write(bytes)?;
        if written == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "short temp write",
            ));
        }
        bytes = &bytes[written..];
    }
    Ok(())
}

pub(super) fn map_source_failure(failure: SourceFailure) -> PrintServiceOutcome {
    let reason = match failure {
        SourceFailure::Missing => PrintServiceFailure::SourceMissing,
        SourceFailure::NotRegular => PrintServiceFailure::SourceNotRegular,
        SourceFailure::TooLarge { actual } => PrintServiceFailure::SourceTooLarge {
            actual,
            limit: MAX_PRINT_PDF_BYTES,
        },
        SourceFailure::Unreadable => PrintServiceFailure::SourceUnreadable,
    };
    PrintServiceOutcome::Failed {
        stage: PrintServiceStage::ValidateSource,
        reason,
        cleanup: PrintTempCleanup::NotNeeded,
    }
}

pub(super) fn map_copy_failure(
    failure: CopyFailure,
    cleanup: PrintTempCleanup,
) -> PrintServiceOutcome {
    match failure {
        CopyFailure::Cancelled => PrintServiceOutcome::Cancelled { cleanup },
        CopyFailure::Read => PrintServiceOutcome::Failed {
            stage: PrintServiceStage::CopyToPrivateTemp,
            reason: PrintServiceFailure::SourceUnreadable,
            cleanup,
        },
        CopyFailure::Write => PrintServiceOutcome::Failed {
            stage: PrintServiceStage::CopyToPrivateTemp,
            reason: PrintServiceFailure::TempWriteFailed,
            cleanup,
        },
        CopyFailure::TooLarge { actual } => PrintServiceOutcome::Failed {
            stage: PrintServiceStage::CopyToPrivateTemp,
            reason: PrintServiceFailure::SourceTooLarge {
                actual,
                limit: MAX_PRINT_PDF_BYTES,
            },
            cleanup,
        },
    }
}
