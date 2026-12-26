//! Atomic no-clobber publish (O_TMPFILE + linkat AT_EMPTY_PATH) and safe cleanup.

use crate::sys;
use crate::validation::validate_pdf_bytes;
use crate::{GateError, PublishOutcome};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::io::AsRawFd;
use std::path::Path;

#[derive(Debug, Clone, Copy, Default)]
pub struct Hooks {
    pub fail_before_copy: bool,
    pub fail_before_fsync: bool,
    pub fail_before_link: bool,
    pub fail_dir_fsync: bool,
    pub force_tmpfile_unsupported: bool,
}

fn open_target_dir(base_dir: &File, target_rel: &str) -> Result<File, GateError> {
    if !base_dir.metadata().map(|m| m.is_dir()).unwrap_or(false) {
        return Err(GateError::PublishFailed("BaseDir"));
    }
    sys::open_rel(
        base_dir.as_raw_fd(),
        target_rel,
        sys::O_RDONLY | sys::O_DIRECTORY | sys::O_CLOEXEC | sys::O_NOFOLLOW,
        0,
    )
    .map_err(|e| {
        if matches!(e.raw_os_error(), Some(22) | Some(95) | Some(38)) {
            GateError::PublishFailed("Unsupported")
        } else {
            GateError::PublishFailed("TargetDir")
        }
    })
}

/// Publish through a caller-supplied trusted base dirfd; never reopens `base`
/// by path. Relative target resolution uses openat2(BENEATH|NO_SYMLINKS).
pub fn publish(
    base_dir: &File,
    target_rel: &str,
    target_name: &str,
    pdf: &[u8],
    hooks: &Hooks,
) -> Result<PublishOutcome, GateError> {
    if target_name != "main.pdf" || target_rel.is_empty() || target_rel.contains('/') {
        return Err(GateError::PublishFailed("InvalidTarget"));
    }
    let target_dir = open_target_dir(base_dir, target_rel)?;
    if hooks.force_tmpfile_unsupported {
        return Err(GateError::PublishFailed("Unsupported"));
    }
    let mut tmp = sys::open_tmpfile_at(target_dir.as_raw_fd(), 0o600)
        .map_err(|_| GateError::PublishFailed("Unsupported"))?;
    if hooks.fail_before_copy {
        return Err(GateError::PublishFailed("FailpointBeforeCopy"));
    }
    tmp.write_all(pdf).map_err(|_| GateError::PublishFailed("Write"))?;
    if hooks.fail_before_fsync {
        return Err(GateError::PublishFailed("FailpointBeforeFsync"));
    }
    tmp.sync_all().map_err(|_| GateError::PublishFailed("Fsync"))?;
    // Re-verify header/tail/size on the exact staging inode before linking.
    tmp.seek(SeekFrom::Start(0)).map_err(|_| GateError::PublishFailed("Verify"))?;
    let mut check = Vec::new();
    tmp.read_to_end(&mut check).map_err(|_| GateError::PublishFailed("Verify"))?;
    if check.len() != pdf.len() || validate_pdf_bytes(&check).is_err() {
        return Err(GateError::PdfInvalid);
    }
    if hooks.fail_before_link {
        return Err(GateError::PublishFailed("FailpointBeforeLink"));
    }
    match sys::linkat_empty(tmp.as_raw_fd(), target_dir.as_raw_fd(), target_name) {
        Ok(()) => {}
        Err(e) if e.raw_os_error() == Some(sys::EEXIST) => return Err(GateError::TargetExists),
        Err(_) => return Err(GateError::PublishFailed("Link")),
    }
    if hooks.fail_dir_fsync {
        return Ok(PublishOutcome::DurabilityUnknown);
    }
    match target_dir.sync_all() {
        Ok(()) => Ok(PublishOutcome::Published),
        Err(_) => Ok(PublishOutcome::DurabilityUnknown),
    }
}

fn cleanup_children(dirfd: i32, prefix: &str, leftovers: &mut Vec<String>) {
    let names = match sys::list_dir_names(dirfd, usize::MAX) {
        Ok(n) => n,
        Err(_) => {
            leftovers.push(prefix.to_string());
            return;
        }
    };
    for raw in names {
        let name = String::from_utf8_lossy(&raw).into_owned();
        let child = format!("{prefix}/{name}");
        let child_dir = sys::open_rel(
            dirfd,
            &name,
            sys::O_RDONLY | sys::O_DIRECTORY | sys::O_CLOEXEC | sys::O_NOFOLLOW,
            0,
        );
        if let Ok(dir) = child_dir {
            cleanup_children(dir.as_raw_fd(), &child, leftovers);
            if let Ok(meta) = dir.metadata() {
                if meta.is_dir() {
                    if sys::unlink_at(dirfd, &name, sys::AT_REMOVEDIR).is_err() {
                        leftovers.push(child);
                    }
                }
            }
        } else if sys::unlink_at(dirfd, &name, 0).is_err() {
            leftovers.push(child);
        }
    }
}

fn cleanup_one(base_fd: i32, rel: &str) -> Vec<String> {
    if rel.is_empty() || rel.contains('/') || rel == "." || rel == ".." {
        return vec![rel.to_string()];
    }
    let dir = match sys::open_rel(
        base_fd,
        rel,
        sys::O_RDONLY | sys::O_DIRECTORY | sys::O_CLOEXEC | sys::O_NOFOLLOW,
        0,
    ) {
        Ok(d) => d,
        Err(e) if e.raw_os_error() == Some(2) => return Vec::new(),
        Err(_) => return vec![rel.to_string()],
    };
    let mut leftovers = Vec::new();
    cleanup_children(dir.as_raw_fd(), rel, &mut leftovers);
    drop(dir);
    if leftovers.is_empty() && sys::unlink_at(base_fd, rel, sys::AT_REMOVEDIR).is_err() {
        leftovers.push(rel.to_string());
    }
    leftovers
}

pub fn cleanup(base: &Path, rels: &[String]) -> Result<(), GateError> {
    let base_file = sys::open_checked_dir(base)
        .map_err(|_| GateError::CleanupFailed(vec!["base".into()]))?;
    let base_fd = base_file.as_raw_fd();
    let mut leftovers = Vec::new();
    for rel in rels {
        leftovers.extend(cleanup_one(base_fd, rel));
    }
    if leftovers.is_empty() {
        Ok(())
    } else {
        Err(GateError::CleanupFailed(leftovers))
    }
}

#[cfg(test)]
pub fn test_create_unnamed_tmpfile(
    base_dir: &File,
    target_rel: &str,
    bytes: &[u8],
) -> Result<(), GateError> {
    let target_dir = open_target_dir(base_dir, target_rel)?;
    let mut tmp = sys::open_tmpfile_at(target_dir.as_raw_fd(), 0o600)
        .map_err(|_| GateError::PublishFailed("Unsupported"))?;
    tmp.write_all(bytes).map_err(|_| GateError::PublishFailed("Write"))?;
    tmp.sync_all().map_err(|_| GateError::PublishFailed("Fsync"))?;
    sys::self_sigkill();
    Ok(())
}

