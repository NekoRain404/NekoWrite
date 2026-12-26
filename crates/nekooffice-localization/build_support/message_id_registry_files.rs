//! Bounded filesystem reads and scans for `message_id_registry`.

use super::RegistryError::*;
use super::support::{check_base_counts, entry_order, io_error, limit_error, parse_slice_name};
use super::{BASE_A, BASE_B, MAX_FILE_BYTES, MAX_TOTAL_BYTES, RegistryError, SliceFile, SliceKind};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

struct ScannedFile {
    name: String,
    path: PathBuf,
    identity: Option<(u64, u64)>,
}

// Unix compares (dev, ino) to detect scan-to-open replacement. Non-Unix returns
// None, so only symlink/file-type checks apply and same-type swaps are undetected.
fn metadata_identity(metadata: &fs::Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        Some((metadata.dev(), metadata.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        None
    }
}

fn scan_entries(root: &Path) -> Result<Vec<ScannedFile>, RegistryError> {
    let root_name = "src/message_id_slices";
    let meta = match fs::symlink_metadata(root) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(MissingSlicesDir);
        }
        Err(error) => return Err(io_error(root_name, error)),
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(InvalidFileType {
            file: root_name.to_owned(),
        });
    }
    let mut dir_entries = fs::read_dir(root)
        .map_err(|error| io_error(root_name, error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| io_error(root_name, error))?;
    // Sort before validation/duplicate checks so error selection and reads never
    // depend on read_dir order.
    dir_entries.sort_by_cached_key(|entry| entry_order(&entry.file_name()));

    let mut entries = Vec::with_capacity(dir_entries.len());
    let mut prefixes: HashMap<u32, String> = HashMap::new();
    let mut has_a = false;
    let mut has_b = false;
    for entry in dir_entries {
        let raw_name = entry.file_name();
        let name = raw_name
            .to_str()
            .ok_or_else(|| InvalidFileName {
                name: raw_name.to_string_lossy().into_owned(),
                reason: "non-UTF-8 filename",
            })?
            .to_owned();
        let file_type = entry.file_type().map_err(|error| io_error(&name, error))?;
        if file_type.is_symlink() || !file_type.is_file() {
            return Err(InvalidFileType { file: name });
        }
        let metadata =
            fs::symlink_metadata(entry.path()).map_err(|error| io_error(&name, error))?;
        if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
            return Err(InvalidFileType { file: name });
        }
        match parse_slice_name(&name)? {
            SliceKind::BaseA => has_a = true,
            SliceKind::BaseB => has_b = true,
            SliceKind::Slice(prefix) => {
                if let Some(first) = prefixes.get(&prefix) {
                    return Err(DuplicateSlicePrefix {
                        prefix,
                        first: first.clone(),
                        second: name,
                    });
                }
                prefixes.insert(prefix, name.clone());
            }
        }
        entries.push(ScannedFile {
            name,
            path: entry.path(),
            identity: metadata_identity(&metadata),
        });
    }
    if !has_a {
        return Err(MissingBase(BASE_A));
    }
    if !has_b {
        return Err(MissingBase(BASE_B));
    }
    Ok(entries)
}

fn open_checked(file: &ScannedFile) -> Result<File, RegistryError> {
    // Re-check immediately before open and compare the opened handle identity to close
    // the scan-to-read replacement window (a symlink or different inode is refused).
    let before = fs::symlink_metadata(&file.path).map_err(|error| io_error(&file.name, error))?;
    if before.file_type().is_symlink() || !before.file_type().is_file() {
        return Err(InvalidFileType {
            file: file.name.clone(),
        });
    }
    if let Some(expected) = file.identity
        && metadata_identity(&before) != Some(expected)
    {
        return Err(Io {
            file: file.name.clone(),
            detail: "file identity changed after scan".to_owned(),
        });
    }
    let handle = File::open(&file.path).map_err(|error| io_error(&file.name, error))?;
    let opened = handle
        .metadata()
        .map_err(|error| io_error(&file.name, error))?;
    if !opened.file_type().is_file() {
        return Err(InvalidFileType {
            file: file.name.clone(),
        });
    }
    if let Some(expected) = file.identity
        && metadata_identity(&opened) != Some(expected)
    {
        return Err(Io {
            file: file.name.clone(),
            detail: "file identity changed after scan".to_owned(),
        });
    }
    Ok(handle)
}

fn count_raw_file(file: &ScannedFile) -> Result<usize, RegistryError> {
    // In-limit base counts stay ahead of line/UTF-8/size checks. An oversized base
    // cannot be counted without unbounded I/O, so it reports LimitExceeded for that
    // base during counting (BaseA before BaseB).
    let handle = open_checked(file)?;
    let metadata = handle
        .metadata()
        .map_err(|error| io_error(&file.name, error))?;
    let len = usize::try_from(metadata.len()).unwrap_or(usize::MAX);
    if len > MAX_FILE_BYTES {
        return Err(limit_error(Some(&file.name), None, MAX_FILE_BYTES, len));
    }
    let mut handle = handle.take(MAX_FILE_BYTES as u64 + 1);
    let mut count = 0usize;
    let mut bytes_read = 0usize;
    let mut has_content = false;
    let mut is_comment = false;
    let mut buffer = [0u8; 8192];
    loop {
        let read = handle
            .read(&mut buffer)
            .map_err(|error| io_error(&file.name, error))?;
        if read == 0 {
            break;
        }
        bytes_read = bytes_read.saturating_add(read);
        if bytes_read > MAX_FILE_BYTES {
            return Err(limit_error(
                Some(&file.name),
                None,
                MAX_FILE_BYTES,
                bytes_read,
            ));
        }
        for &byte in &buffer[..read] {
            if byte == b'\n' {
                if has_content && !is_comment {
                    count += 1;
                }
                has_content = false;
                is_comment = false;
            } else if !byte.is_ascii_whitespace() && !has_content {
                has_content = true;
                is_comment = byte == b'#';
            }
        }
    }
    if has_content && !is_comment {
        count += 1;
    }
    Ok(count)
}

fn read_limited(file: &ScannedFile, total_bytes: &mut usize) -> Result<String, RegistryError> {
    let handle = open_checked(file)?;
    let metadata = handle
        .metadata()
        .map_err(|error| io_error(&file.name, error))?;
    let len = usize::try_from(metadata.len()).unwrap_or(usize::MAX);
    if len > MAX_FILE_BYTES {
        return Err(limit_error(Some(&file.name), None, MAX_FILE_BYTES, len));
    }
    let remaining = MAX_TOTAL_BYTES.saturating_sub(*total_bytes);
    if len > remaining {
        return Err(limit_error(
            None,
            None,
            MAX_TOTAL_BYTES,
            total_bytes.saturating_add(len),
        ));
    }
    let cap = MAX_FILE_BYTES.min(remaining).saturating_add(1) as u64;
    let mut bytes = Vec::new();
    handle
        .take(cap)
        .read_to_end(&mut bytes)
        .map_err(|error| io_error(&file.name, error))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(limit_error(
            Some(&file.name),
            None,
            MAX_FILE_BYTES,
            bytes.len(),
        ));
    }
    if bytes.len() > remaining {
        return Err(limit_error(
            None,
            None,
            MAX_TOTAL_BYTES,
            total_bytes.saturating_add(bytes.len()),
        ));
    }
    *total_bytes = total_bytes.saturating_add(bytes.len());
    String::from_utf8(bytes).map_err(|_| InvalidUtf8 {
        file: file.name.clone(),
    })
}

pub fn load_slices(root: &Path) -> Result<Vec<SliceFile>, RegistryError> {
    let entries = scan_entries(root)?;
    let base_a = entries
        .iter()
        .find(|file| file.name == BASE_A)
        .ok_or(MissingBase(BASE_A))?;
    let base_b = entries
        .iter()
        .find(|file| file.name == BASE_B)
        .ok_or(MissingBase(BASE_B))?;
    let a_count = count_raw_file(base_a)?;
    let b_count = count_raw_file(base_b)?;
    check_base_counts(a_count, b_count)?;

    let mut total_bytes = 0usize;
    let mut slices = Vec::with_capacity(entries.len());
    for entry in entries {
        let text = read_limited(&entry, &mut total_bytes)?;
        slices.push(SliceFile {
            name: entry.name,
            text,
        });
    }
    Ok(slices)
}

#[cfg(all(test, unix))]
#[path = "message_id_registry_files_tests.rs"]
mod tests;
