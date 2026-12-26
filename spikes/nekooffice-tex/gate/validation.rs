//! Output directory validation and bounded evidence inspection.

use crate::sys;
use crate::sha256::Sha256;
use crate::{GateError, OutputRejection, MAX_BLG_BYTES, MAX_ENTRIES, MAX_LOG_BYTES,
            MAX_PDF_BYTES, MAX_TOTAL_BYTES};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::AsRawFd;
use std::path::Path;

thread_local! {
    static SPARSE_UNSUPPORTED_FAILPOINT: Cell<bool> = const { Cell::new(false) };
}

#[cfg(test)]
pub fn set_sparse_unsupported_failpoint(enabled: bool) {
    SPARSE_UNSUPPORTED_FAILPOINT.with(|c| c.set(enabled));
}

pub struct ValidatedOutput {
    pub pdf_bytes: Vec<u8>,
    pub total_bytes: u64,
}

pub struct EntryInfo {
    pub name: String,
    pub kind: String,
    pub size: u64,
    pub sha256: String,
    pub prefix: String,
}

pub struct InspectReport {
    pub entries: Vec<EntryInfo>,
    pub total_bytes: u64,
    pub symlink_count: usize,
}

fn open_base(base: &Path) -> Result<File, GateError> {
    sys::open_checked_dir(base).map_err(|e| {
        if matches!(e.raw_os_error(), Some(22) | Some(95) | Some(38)) {
            GateError::OutputRejected(OutputRejection::Unsupported)
        } else {
            GateError::InternalFailure
        }
    })
}

fn open_out(base_fd: i32, rel: &str) -> Result<File, GateError> {
    sys::open_rel(
        base_fd,
        rel,
        sys::O_RDONLY | sys::O_DIRECTORY | sys::O_CLOEXEC | sys::O_NOFOLLOW,
        0,
    )
    .map_err(|e| {
        if matches!(e.raw_os_error(), Some(22) | Some(95) | Some(38)) {
            GateError::OutputRejected(OutputRejection::Unsupported)
        } else {
            GateError::InternalFailure
        }
    })
}

fn open_entry(out_fd: i32, name: &str) -> Result<File, GateError> {
    match sys::open_rel(
        out_fd,
        name,
        sys::O_RDONLY | sys::O_CLOEXEC | sys::O_NOFOLLOW | sys::O_NONBLOCK,
        0,
    ) {
        Ok(f) => Ok(f),
        Err(e) => match e.raw_os_error() {
            Some(22) | Some(95) | Some(38) => {
                Err(GateError::OutputRejected(OutputRejection::Unsupported))
            }
            _ => Err(GateError::OutputRejected(OutputRejection::EntryKind)),
        },
    }
}

fn sorted_names(out_fd: i32, cap: usize) -> Result<Vec<String>, GateError> {
    let raw = sys::list_dir_names(out_fd, cap).map_err(|e| {
        if matches!(e.raw_os_error(), Some(22) | Some(95) | Some(38)) {
            GateError::OutputRejected(OutputRejection::Unsupported)
        } else {
            GateError::OutputRejected(OutputRejection::Unsupported)
        }
    })?;
    let mut names: Vec<String> = Vec::with_capacity(raw.len());
    for name in raw {
        match String::from_utf8(name) {
            Ok(s) => names.push(s),
            Err(e) => {
                let _ = std::ffi::OsString::from_vec(e.into_bytes());
                return Err(GateError::OutputRejected(OutputRejection::UnexpectedEntry));
            }
        }
    }
    names.sort();
    Ok(names)
}

fn check_sparse(fd: i32, size: u64) -> Result<(), GateError> {
    #[cfg(test)]
    if SPARSE_UNSUPPORTED_FAILPOINT.with(|c| c.get()) {
        return Err(GateError::OutputRejected(OutputRejection::Unsupported));
    }
    match sys::detect_holes(fd, size) {
        Ok(false) => Ok(()),
        Ok(true) => Err(GateError::OutputRejected(OutputRejection::Sparse)),
        Err(e) => {
            if sys::sparse_error_is_unsupported(&e) {
                Err(GateError::OutputRejected(OutputRejection::Unsupported))
            } else {
                Err(GateError::OutputRejected(OutputRejection::Unsupported))
            }
        }
    }
}

#[allow(dead_code)]
pub fn sparse_errno_is_unsupported_raw(errno: i32) -> bool {
    matches!(errno, sys::EINVAL | sys::ENOTSUP)
}

/// Validate the private /out directory and return validated PDF bytes.
#[allow(dead_code)]
pub fn validate_output(base: &Path, out_rel: &str) -> Result<ValidatedOutput, GateError> {
    let base_file = open_base(base)?;
    validate_output_at(&base_file, out_rel)
}

/// Validate using an already-open trusted base dirfd (no path reopen).
pub fn validate_output_at(base_file: &File, out_rel: &str) -> Result<ValidatedOutput, GateError> {
    let out_file = open_out(base_file.as_raw_fd(), out_rel)?;
    let out_fd = out_file.as_raw_fd();
    let names = sorted_names(out_fd, MAX_ENTRIES + 1)?;
    if names.len() > MAX_ENTRIES {
        return Err(GateError::OutputRejected(OutputRejection::Entries));
    }
    let mut seen: HashSet<&str> = HashSet::new();
    for n in &names {
        if !seen.insert(n.as_str()) {
            return Err(GateError::OutputRejected(OutputRejection::DuplicateName));
        }
    }
    let mut files: HashMap<String, File> = HashMap::new();
    let mut sizes: HashMap<String, u64> = HashMap::new();
    for name in &names {
        if name != "main.pdf" && name != "main.log" && name != "main.blg" {
            return Err(GateError::OutputRejected(OutputRejection::UnexpectedEntry));
        }
        let file = open_entry(out_fd, name)?;
        let meta = file.metadata().map_err(|_| GateError::OutputRejected(OutputRejection::EntryKind))?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Err(GateError::OutputRejected(OutputRejection::EntryKind));
        }
        sizes.insert(name.clone(), meta.len());
        files.insert(name.clone(), file);
    }
    // Per-file checks in fixed order: log -> blg -> pdf.
    for (name, limit, rej) in [
        ("main.log", MAX_LOG_BYTES, OutputRejection::LogTooLarge),
        ("main.blg", MAX_BLG_BYTES, OutputRejection::BlgTooLarge),
        ("main.pdf", MAX_PDF_BYTES, OutputRejection::PdfTooLarge),
    ] {
        if let Some(file) = files.get(name) {
            let size = *sizes.get(name).unwrap_or(&0);
            check_sparse(file.as_raw_fd(), size)?;
            if size > limit {
                return Err(GateError::OutputRejected(rej));
            }
        }
    }
    let total: u64 = sizes.values().sum();
    if total > MAX_TOTAL_BYTES {
        return Err(GateError::OutputRejected(OutputRejection::TotalBytes));
    }
    let pdf = match files.get_mut("main.pdf") {
        Some(f) => f,
        None => return Err(GateError::PdfInvalid),
    };
    let pdf_size = *sizes.get("main.pdf").unwrap_or(&0) as usize;
    let mut bytes = Vec::with_capacity(pdf_size);
    pdf.seek(SeekFrom::Start(0)).map_err(|_| GateError::PdfInvalid)?;
    pdf.take((MAX_PDF_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| GateError::PdfInvalid)?;
    if bytes.len() != pdf_size {
        return Err(GateError::PdfInvalid);
    }
    if validate_pdf_bytes(&bytes).is_err() {
        return Err(GateError::PdfInvalid);
    }
    Ok(ValidatedOutput { pdf_bytes: bytes, total_bytes: total })
}

/// Pre-launch empty /out check (all entries incl hidden count).
pub fn check_empty(base: &Path, rel: &str) -> Result<(), GateError> {
    let base_file = open_base(base)?;
    let out_file = open_out(base_file.as_raw_fd(), rel)?;
    let names = sorted_names(out_file.as_raw_fd(), 1)?;
    if names.is_empty() {
        Ok(())
    } else {
        Err(GateError::OutputRejected(OutputRejection::Entries))
    }
}

/// Return a short reason string for invalid PDF bytes (evidence/tests).
pub fn pdf_problem(bytes: &[u8]) -> Option<&'static str> {
    if bytes.is_empty() {
        return Some("empty");
    }
    if !bytes.starts_with(b"%PDF-") {
        return Some("bad_magic");
    }
    let eof_pos = match find_last(bytes, b"%%EOF") {
        Some(p) => p,
        None => return Some("no_eof"),
    };
    if bytes[eof_pos + 5..].iter().any(|b| !b.is_ascii_whitespace()) {
        return Some("trailing_garbage");
    }
    let before_eof = &bytes[..eof_pos];
    let sx_pos = match find_last(before_eof, b"startxref") {
        Some(p) => p,
        None => return Some("no_startxref"),
    };
    let mut i = sx_pos + b"startxref".len();
    if i >= bytes.len() || !bytes[i].is_ascii_whitespace() {
        return Some("bad_startxref");
    }
    while i < before_eof.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let start_digits = i;
    while i < before_eof.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == start_digits || i - start_digits > 12 {
        return Some("bad_startxref");
    }
    let offset: usize = match std::str::from_utf8(&bytes[start_digits..i])
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
    {
        Some(v) => v,
        None => return Some("bad_startxref"),
    };
    if bytes[i..eof_pos].iter().any(|b| !b.is_ascii_whitespace()) {
        return Some("bad_startxref");
    }
    if offset >= before_eof.len() || offset >= sx_pos {
        return Some("startxref_range");
    }
    if !looks_like_xref(bytes, offset) {
        return Some("startxref_target");
    }
    None
}

fn find_last(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).rposition(|w| w == needle)
}

fn looks_like_xref(bytes: &[u8], offset: usize) -> bool {
    let rest = &bytes[offset..];
    if rest.starts_with(b"xref")
        && rest.get(4).is_some_and(|b| b.is_ascii_whitespace())
    {
        return true;
    }
    // Fixed Tectonic/xdvipdfmx output emits an xref stream object:
    // "<n> <g> obj\n<</Type/XRef ...>> stream ...".
    let mut i = 0;
    let window = rest.len().min(512);
    let w = &rest[..window];
    while i < w.len() && w[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return false;
    }
    let mut saw_ws = false;
    while i < w.len() && w[i].is_ascii_whitespace() {
        saw_ws = true;
        i += 1;
    }
    if !saw_ws {
        return false;
    }
    while i < w.len() && w[i].is_ascii_digit() {
        i += 1;
    }
    if i >= w.len() || !w[i].is_ascii_whitespace() {
        return false;
    }
    while i < w.len() && w[i].is_ascii_whitespace() {
        i += 1;
    }
    if !w[i..].starts_with(b"obj") {
        return false;
    }
    i += 3;
    w[i..].windows(5).any(|x| x == b"/Type")
        && w[i..].windows(4).any(|x| x == b"XRef")
}

pub fn validate_pdf_bytes(bytes: &[u8]) -> Result<(), &'static str> {
    match pdf_problem(bytes) {
        None => Ok(()),
        Some(reason) => Err(reason),
    }
}

/// Evidence-only bounded inspection of /out; never publishes and never fails on
/// oversized/unexpected entries (unless the base/out directory itself is weird).
pub fn inspect_output(
    base: &Path,
    rel: &str,
    bounded_dir: &Path,
) -> Result<InspectReport, GateError> {
    let base_file = open_base(base)?;
    let out_file = match open_out(base_file.as_raw_fd(), rel) {
        Ok(f) => f,
        Err(e) => {
            if e == GateError::InternalFailure {
                return Ok(InspectReport {
                    entries: Vec::new(),
                    total_bytes: 0,
                    symlink_count: 0,
                });
            }
            return Err(e);
        }
    };
    let out_fd = out_file.as_raw_fd();
    let raw_names = sys::list_dir_names(out_fd, 32)
        .map_err(|_| GateError::InternalFailure)?;
    let mut names: Vec<String> = raw_names
        .into_iter()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect();
    names.sort();
    if let Err(_) = std::fs::create_dir_all(bounded_dir) {
        return Err(GateError::InternalFailure);
    }
    let mut entries = Vec::new();
    let mut total_bytes = 0u64;
    let mut symlink_count = 0usize;
    for name in names {
        let entry_path = bounded_dir.join(format!("{name}.prefix"));
        let (kind, size, sha, prefix) = match open_entry(out_fd, &name) {
            Ok(mut f) => {
                let meta = match f.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                let mode = meta.mode() & 0o170000;
                if mode == 0o040000 {
                    ("dir".to_string(), 0u64, String::new(), String::new())
                } else if mode == 0o100000 {
                    let size = meta.len();
                    let mut hash = Sha256::new();
                    let mut buf = [0u8; 8192];
                    let mut prefix_written = String::new();
                    let mut prefix_buf = Vec::new();
                    loop {
                        let n = match f.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => n,
                            Err(_) => break,
                        };
                        hash.update(&buf[..n]);
                        if prefix_buf.len() < 4096
                            && (name == "main.log" || name == "main.blg")
                        {
                            let take = (4096 - prefix_buf.len()).min(n);
                            prefix_buf.extend_from_slice(&buf[..take]);
                        }
                    }
                    if !prefix_buf.is_empty() {
                        if let Ok(mut pf) = File::create(&entry_path) {
                            let _ = pf.write_all(&prefix_buf);
                            let _ = pf.sync_all();
                            prefix_written = format!("{name}.prefix");
                        }
                    }
                    let hex: String = hash.finish().iter().map(|b| format!("{b:02x}")).collect();
                    ("file".to_string(), size, hex, prefix_written)
                } else if mode == 0o010000 {
                    ("fifo".to_string(), 0u64, String::new(), String::new())
                } else if mode == 0o140000 {
                    ("socket".to_string(), 0u64, String::new(), String::new())
                } else {
                    ("other".to_string(), 0u64, String::new(), String::new())
                }
            }
            Err(_) => {
                symlink_count += 1;
                ("symlink_or_unopenable".to_string(), 0u64, String::new(), String::new())
            }
        };
        total_bytes += size;
        entries.push(EntryInfo { name, kind, size, sha256: sha, prefix });
    }
    Ok(InspectReport { entries, total_bytes, symlink_count })
}
