// Deterministic /out scan, claim decision and publish model for the
// output-quota spike. Probe-only: this is not a product API, and the
// thresholds used by the runner are test values, not frozen constants.
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

// Linux x86_64 O_NOFOLLOW (asm-generic 0400000 oct). Reading with O_NOFOLLOW
// plus the symlink_metadata check makes a symlink swap fail closed.
const O_NOFOLLOW: i32 = 0x20000;
const MAX_SCAN_ENTRIES: u64 = 100_000;
const MAX_SCAN_DEPTH: usize = 64;

#[derive(Clone, Debug)]
pub struct FileFact {
    pub rel: String,
    pub bytes: u64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
}

#[derive(Clone, Debug)]
pub struct ScanSummary {
    pub file_count: u64,
    pub total_bytes: u64,
    pub dir_count: u64,
    pub max_files: u64,
    pub max_total_bytes: u64,
    pub exceeded_files: bool,
    pub exceeded_bytes: bool,
    pub files: Vec<FileFact>,
}

impl ScanSummary {
    pub fn accepted(&self) -> bool {
        !self.exceeded_files && !self.exceeded_bytes
    }

    pub fn reject_reason(&self) -> Option<&'static str> {
        if self.exceeded_files {
            Some("quota_files_exceeded")
        } else if self.exceeded_bytes {
            Some("quota_bytes_exceeded")
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanErrorKind {
    Missing,
    NotDir,
    Symlink,
    NonRegular,
    Unreadable,
    TooManyEntries,
    Overflow,
}

impl fmt::Display for ScanErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ScanErrorKind::Missing => "missing",
            ScanErrorKind::NotDir => "not_dir",
            ScanErrorKind::Symlink => "symlink",
            ScanErrorKind::NonRegular => "non_regular",
            ScanErrorKind::Unreadable => "unreadable",
            ScanErrorKind::TooManyEntries => "too_many_entries",
            ScanErrorKind::Overflow => "overflow",
        };
        f.write_str(text)
    }
}

#[derive(Clone, Debug)]
pub struct ScanError {
    pub kind: ScanErrorKind,
    pub rel: String,
    pub detail: String,
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} rel={} detail={}", self.kind, self.rel, self.detail)
    }
}

struct ScanBuilder {
    files: Vec<FileFact>,
    file_count: u64,
    total_bytes: u64,
    dir_count: u64,
    visited: u64,
}

fn scan_error(kind: ScanErrorKind, rel: &str, detail: impl Into<String>) -> ScanError {
    ScanError {
        kind,
        rel: rel.to_string(),
        detail: detail.into(),
    }
}

fn rel_of(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}/{name}")
    }
}

fn scan_dir(dir: &Path, rel: &str, depth: usize, out: &mut ScanBuilder) -> Result<(), ScanError> {
    if depth > MAX_SCAN_DEPTH {
        return Err(scan_error(
            ScanErrorKind::TooManyEntries,
            rel,
            format!("depth>{MAX_SCAN_DEPTH}"),
        ));
    }
    let entries = fs::read_dir(dir)
        .map_err(|e| scan_error(ScanErrorKind::Unreadable, rel, e.to_string()))?;
    let mut names: Vec<std::ffi::OsString> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| scan_error(ScanErrorKind::Unreadable, rel, e.to_string()))?;
        names.push(entry.file_name());
    }
    names.sort();
    for name in names {
        let name_text = name.to_string_lossy().into_owned();
        let child_rel = rel_of(rel, &name_text);
        let path = dir.join(&name);
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| scan_error(ScanErrorKind::Unreadable, &child_rel, e.to_string()))?;
        let file_type = meta.file_type();
        if file_type.is_symlink() {
            return Err(scan_error(
                ScanErrorKind::Symlink,
                &child_rel,
                "refusing to follow symlink",
            ));
        }
        if file_type.is_dir() {
            out.dir_count += 1;
            scan_dir(&path, &child_rel, depth + 1, out)?;
            continue;
        }
        if !file_type.is_file() {
            return Err(scan_error(
                ScanErrorKind::NonRegular,
                &child_rel,
                format!("mode=0o{:o}", meta.mode() & 0o170000),
            ));
        }
        out.visited += 1;
        if out.visited > MAX_SCAN_ENTRIES {
            return Err(scan_error(
                ScanErrorKind::TooManyEntries,
                &child_rel,
                format!("entries>{MAX_SCAN_ENTRIES}"),
            ));
        }
        // Verify readability without following symlinks; a permission error
        // or a raced symlink fails closed.
        OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW)
            .open(&path)
            .map_err(|e| scan_error(ScanErrorKind::Unreadable, &child_rel, e.to_string()))?;
        out.file_count = out
            .file_count
            .checked_add(1)
            .ok_or_else(|| scan_error(ScanErrorKind::Overflow, &child_rel, "file_count"))?;
        out.total_bytes = out
            .total_bytes
            .checked_add(meta.len())
            .ok_or_else(|| scan_error(ScanErrorKind::Overflow, &child_rel, "total_bytes"))?;
        out.files.push(FileFact {
            rel: child_rel,
            bytes: meta.len(),
            mode: meta.mode() & 0o7777,
            uid: meta.uid(),
            gid: meta.gid(),
        });
    }
    Ok(())
}

/// Scan `dir` recursively without following symlinks. Regular files are
/// counted (and opened O_NOFOLLOW to reject unreadable entries); symlinks,
/// non-regular entries, unreadable entries and oversized scans fail closed
/// with Err. Quota overruns return Ok(summary) with exceeded flags set.
pub fn scan_out(
    dir: &Path,
    max_files: u64,
    max_total_bytes: u64,
) -> Result<ScanSummary, ScanError> {
    let root = fs::symlink_metadata(dir)
        .map_err(|e| scan_error(ScanErrorKind::Missing, ".", e.to_string()))?;
    if root.file_type().is_symlink() {
        return Err(scan_error(
            ScanErrorKind::Symlink,
            ".",
            "out root is a symlink",
        ));
    }
    if !root.is_dir() {
        return Err(scan_error(ScanErrorKind::NotDir, ".", "out root is not a dir"));
    }
    let mut builder = ScanBuilder {
        files: Vec::new(),
        file_count: 0,
        total_bytes: 0,
        dir_count: 0,
        visited: 0,
    };
    scan_dir(dir, "", 0, &mut builder)?;
    Ok(ScanSummary {
        file_count: builder.file_count,
        total_bytes: builder.total_bytes,
        dir_count: builder.dir_count,
        max_files,
        max_total_bytes,
        exceeded_files: builder.file_count > max_files,
        exceeded_bytes: builder.total_bytes > max_total_bytes,
        files: builder.files,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimDecision {
    Accept { file_count: u64, total_bytes: u64 },
    Reject { reason: String },
}

impl ClaimDecision {
    pub fn accepted(&self) -> bool {
        matches!(self, ClaimDecision::Accept { .. })
    }

    pub fn label(&self) -> String {
        match self {
            ClaimDecision::Accept {
                file_count,
                total_bytes,
            } => format!("accept files={file_count} bytes={total_bytes}"),
            ClaimDecision::Reject { reason } => format!("reject reason={reason}"),
        }
    }
}

/// Probe-side model of the claim gate: only a successful worker exit, an OK
/// SAVE_AS reply, a complete output, and a scan within quota can be claimed.
/// Product claim/commit is NKO-016/106; this is evidence for the spike only.
pub fn claim_decision(
    worker_exit_ok: bool,
    save_reply_ok: bool,
    output_valid: bool,
    scan: &Result<ScanSummary, ScanError>,
) -> ClaimDecision {
    if !worker_exit_ok {
        return ClaimDecision::Reject {
            reason: "worker_exit_not_success".to_string(),
        };
    }
    if !save_reply_ok {
        return ClaimDecision::Reject {
            reason: "save_reply_not_ok".to_string(),
        };
    }
    if !output_valid {
        return ClaimDecision::Reject {
            reason: "output_incomplete_or_invalid".to_string(),
        };
    }
    match scan {
        Err(error) => ClaimDecision::Reject {
            reason: format!("scan_fail_closed:{error}"),
        },
        Ok(summary) => {
            if let Some(reason) = summary.reject_reason() {
                ClaimDecision::Reject {
                    reason: reason.to_string(),
                }
            } else if !summary.accepted() {
                ClaimDecision::Reject {
                    reason: "quota_exceeded".to_string(),
                }
            } else {
                ClaimDecision::Accept {
                    file_count: summary.file_count,
                    total_bytes: summary.total_bytes,
                }
            }
        }
    }
}

/// Probe-local publish model: copy a claimed regular-file set into a fresh
/// publish dir. Never called on Reject. This does not model product commit or
/// atomic replace; it only records that a rejected claim publishes nothing.
pub fn publish_claimed(
    out_dir: &Path,
    publish_dir: &Path,
    decision: &ClaimDecision,
    files: &[FileFact],
) -> io::Result<u64> {
    if matches!(decision, ClaimDecision::Reject { .. }) {
        return Ok(0);
    }
    fs::create_dir_all(publish_dir)?;
    let mut copied = 0u64;
    for fact in files {
        // rel comes from scan_out (no leading /, no .. components).
        let src = out_dir.join(&fact.rel);
        let dst = publish_dir.join(&fact.rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = fs::copy(&src, &dst)?;
        copied += bytes;
    }
    Ok(copied)
}

/// Read the user xattrs of a file via getfattr (host-side tool). Missing
/// xattrs return "none"; unavailable tooling is recorded, not hidden.
pub fn xattr_summary(path: &Path) -> String {
    match Command::new("/usr/bin/getfattr")
        .args(["-d", "-m", "-", "--absolute-names"])
        .arg(path)
        .output()
    {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout);
            let lines: Vec<String> = text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(str::to_string)
                .collect();
            if lines.is_empty() {
                "none".to_string()
            } else {
                lines.join("|")
            }
        }
        Ok(output) => format!("getfattr_rc={}", output.status.code().unwrap_or(-1)),
        Err(error) => format!("getfattr_err={}", error.kind()),
    }
}

pub fn set_xattr(path: &Path, key: &str, value: &str) -> Result<(), String> {
    let output = Command::new("/usr/bin/setfattr")
        .args(["-n", key, "-v", value])
        .arg(path)
        .output()
        .map_err(|e| format!("setfattr spawn: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "setfattr rc={} stderr={}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[derive(Clone, Debug)]
pub struct ZipCheck {
    pub magic_pk: bool,
    pub eocd: bool,
    pub entries: u16,
    pub complete: bool,
}

/// Lightweight ZIP completeness check: PK magic, a well-formed EOCD whose
/// comment length consumes the tail, and (when entries > 0) a central
/// directory signature inside the file. Enough to reject truncated partial
/// SAVE_AS outputs before the claim gate.
pub fn zip_check(data: &[u8]) -> ZipCheck {
    let magic_pk = data.starts_with(b"PK");
    let mut eocd_found = false;
    let mut entries = 0u16;
    let mut cd_ok = false;
    if data.len() >= 22 {
        let start = data.len().saturating_sub(65557);
        let sig = b"PK\x05\x06";
        let mut found_at = None;
        let mut idx = data.len() - 22;
        loop {
            if idx >= start && &data[idx..idx + 4] == sig {
                let comment_len =
                    u16::from_le_bytes([data[idx + 20], data[idx + 21]]) as usize;
                if idx + 22 + comment_len == data.len() {
                    found_at = Some(idx);
                    break;
                }
            }
            if idx == start {
                break;
            }
            idx -= 1;
        }
        if let Some(at) = found_at {
            eocd_found = true;
            entries = u16::from_le_bytes([data[at + 10], data[at + 11]]);
            let cd_size = u32::from_le_bytes(data[at + 12..at + 16].try_into().unwrap()) as usize;
            let cd_offset =
                u32::from_le_bytes(data[at + 16..at + 20].try_into().unwrap()) as usize;
            cd_ok = if entries == 0 {
                true
            } else {
                cd_offset
                    .checked_add(cd_size)
                    .is_some_and(|end| end <= at && data.get(cd_offset..cd_offset + 4) == Some(b"PK\x01\x02"))
            };
        }
    }
    ZipCheck {
        magic_pk,
        eocd: eocd_found,
        entries,
        complete: magic_pk && eocd_found && cd_ok,
    }
}

/// PDF completeness check: %PDF header and %%EOF trailer in the last KiB.
pub fn pdf_check(data: &[u8]) -> (bool, bool) {
    let header = data.starts_with(b"%PDF-");
    let tail_start = data.len().saturating_sub(1024);
    let eof = data[tail_start..]
        .windows(5)
        .any(|window| window == b"%%EOF");
    (header, eof)
}

pub fn truncate_rel(text: &str, max: usize) -> String {
    if text.len() <= max {
        text.to_string()
    } else {
        format!("{}...", &text[..max])
    }
}

pub fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn copy_tree_regular(src: &Path, dst: &Path, files: &[FileFact]) -> io::Result<u64> {
    fs::create_dir_all(dst)?;
    let mut copied = 0u64;
    for fact in files {
        let from = src.join(&fact.rel);
        let to = dst.join(&fact.rel);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        copied += fs::copy(&from, &to)?;
    }
    Ok(copied)
}

pub fn rel_path_join(root: &Path, rel: &str) -> PathBuf {
    root.join(rel)
}
