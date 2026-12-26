//! Strict read-only ZIP preflight before any Wordcraft reader.

use std::collections::HashSet;

use crate::format::{
    MAX_WRITER_ZIP_CENTRAL_DIRECTORY_BYTES, MAX_WRITER_ZIP_ENTRIES, MAX_WRITER_ZIP_ENTRY_BYTES,
    MAX_WRITER_ZIP_NAME_BYTES, MAX_WRITER_ZIP_TOTAL_BYTES,
};
use crate::preview::WriterCodecError;

pub fn check(bytes: &[u8]) -> Result<(), WriterCodecError> {
    let limits = craft_zip::preflight::Limits {
        max_entries: MAX_WRITER_ZIP_ENTRIES,
        max_central_directory_bytes: MAX_WRITER_ZIP_CENTRAL_DIRECTORY_BYTES,
        max_name_bytes: MAX_WRITER_ZIP_NAME_BYTES,
    };
    craft_zip::preflight::preflight(bytes, limits).map_err(map_end_error)?;

    let mut archive = craft_zip::Archive::open(
        bytes,
        craft_zip::Limits {
            max_entries: MAX_WRITER_ZIP_ENTRIES,
            max_total_bytes: u64::MAX,
        },
    )
    .map_err(map_archive_error)?;
    if archive.has_duplicate_names() {
        return Err(WriterCodecError::InvalidDocument);
    }

    let mut names = HashSet::with_capacity(archive.len());
    let mut total = 0u64;
    for index in 0..archive.len() {
        let Some(name) = archive
            .virtual_entry_name(index)
            .map_err(map_archive_error)?
        else {
            return Err(WriterCodecError::InvalidDocument);
        };
        if !names.insert(name) {
            return Err(WriterCodecError::InvalidDocument);
        }
        let Some(declared) = archive
            .virtual_entry_size(index)
            .map_err(map_archive_error)?
        else {
            return Err(WriterCodecError::InvalidDocument);
        };
        if declared > MAX_WRITER_ZIP_ENTRY_BYTES {
            return Err(WriterCodecError::TooLarge);
        }
        total = add_total(total, declared)?;
    }
    Ok(())
}

fn add_total(total: u64, declared: u64) -> Result<u64, WriterCodecError> {
    let next = total
        .checked_add(declared)
        .ok_or(WriterCodecError::TooLarge)?;
    if next > MAX_WRITER_ZIP_TOTAL_BYTES {
        return Err(WriterCodecError::TooLarge);
    }
    Ok(next)
}

fn map_end_error(error: craft_zip::preflight::Error) -> WriterCodecError {
    use craft_zip::preflight::Error;
    match error {
        Error::TooManyEntries { .. }
        | Error::CentralDirectoryTooLarge { .. }
        | Error::NameTooLong { .. } => WriterCodecError::TooLarge,
        Error::MissingEndRecord | Error::AmbiguousEndRecords | Error::Invalid(_) => {
            WriterCodecError::InvalidDocument
        }
    }
}

fn map_archive_error(error: craft_zip::Error) -> WriterCodecError {
    use craft_zip::Error;
    match error {
        Error::TooManyEntries { .. } | Error::EntryTooLarge { .. } | Error::BudgetSpent { .. } => {
            WriterCodecError::TooLarge
        }
        Error::NotZip(_) | Error::TooManyEndRecords(_) | Error::Entry { .. } | Error::Write(_) => {
            WriterCodecError::InvalidDocument
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_total_overflow_is_too_large() {
        assert_eq!(add_total(u64::MAX, 1), Err(WriterCodecError::TooLarge));
        assert_eq!(
            add_total(MAX_WRITER_ZIP_TOTAL_BYTES, 1),
            Err(WriterCodecError::TooLarge)
        );
        assert_eq!(
            add_total(MAX_WRITER_ZIP_TOTAL_BYTES - 1, 1),
            Ok(MAX_WRITER_ZIP_TOTAL_BYTES)
        );
    }
}
