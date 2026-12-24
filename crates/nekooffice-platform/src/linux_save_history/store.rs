//! Root-relative storage primitives for save history. Every access is bounded,
//! no-follow, owner/mode checked and durable at the explicit fsync points.

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};
#[cfg(test)]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_storage::save_history::{
    HistoryDocumentKey, HistoryPathKey, MAX_HISTORY_HEADER_BYTES, MAX_HISTORY_VERSION_BYTES, hex,
};
use nekooffice_storage::selected_file::SelectedFileTarget;
use rustix::fs::{
    AtFlags, Dir, FileType, Mode, OFlags, fchmod, flistxattr, fstat, fsync, linkat, mkdirat,
    openat, renameat, statat, unlinkat,
};
use rustix::io::Errno;
use rustix::process::geteuid;
use sha2::{Digest, Sha256};

use super::codec::{
    BindingMeta, CodecError, RecordMeta, decode_binding, decode_record, encode_binding,
    encode_record,
};
use crate::linux_verified_root::history_file::HistoryRoot;

#[allow(dead_code)]
#[cfg(test)]
pub(super) static FAIL_TMP_WRITE: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
pub(super) static FAIL_LINK: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
pub(super) static FAIL_FSYNC: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
pub(super) static FAIL_XATTR: AtomicBool = AtomicBool::new(false);

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StoreError {
    StaleRoot,
    Unavailable,
    Corrupt,
    TooLarge,
    Unsafe,
    Cancelled,
    NoHistory,
}

pub(super) struct V1Dirs {
    pub(super) v1: OwnedFd,
    pub(super) paths: OwnedFd,
    pub(super) docs: OwnedFd,
}

fn xattrs_are_empty<Fd: AsFd>(fd: Fd) -> Result<(), StoreError> {
    #[cfg(test)]
    if FAIL_XATTR.load(Ordering::SeqCst) {
        return Err(StoreError::Unsafe);
    }
    let mut buffer = [0u8; 4096];
    match flistxattr(fd, &mut buffer[..]) {
        Ok(0) => Ok(()),
        Ok(len) => {
            let names = &buffer[..len.min(buffer.len())];
            if names.iter().any(|byte| *byte != 0) {
                Err(StoreError::Unsafe)
            } else {
                Ok(())
            }
        }
        // Any listxattr error or overflow fails closed: we cannot prove the
        // history entry has no ACL or non-whitelisted xattr.
        Err(_) => Err(StoreError::Unsafe),
    }
}

fn check_dir(fd: &OwnedFd) -> Result<(), StoreError> {
    xattrs_are_empty(fd)?;
    let stat = fstat(fd).map_err(|_| StoreError::Unavailable)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
        || stat.st_uid != geteuid().as_raw()
        || (stat.st_mode & 0o7777) != 0o700
    {
        return Err(StoreError::Unsafe);
    }
    Ok(())
}

fn open_dir(parent: &OwnedFd, name: &str) -> Result<OwnedFd, StoreError> {
    let fd = openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|error| match error {
        Errno::NOENT => StoreError::NoHistory,
        Errno::LOOP | Errno::ISDIR | Errno::NOTDIR => StoreError::Unsafe,
        _ => StoreError::Unavailable,
    })?;
    check_dir(&fd)?;
    Ok(fd)
}

fn open_or_create_dir(parent: &OwnedFd, name: &str) -> Result<OwnedFd, StoreError> {
    match open_dir(parent, name) {
        Ok(fd) => Ok(fd),
        Err(StoreError::NoHistory) => {
            match mkdirat(parent, name, Mode::RUSR | Mode::WUSR | Mode::XUSR) {
                Ok(()) | Err(Errno::EXIST) => {}
                Err(Errno::LOOP | Errno::NOTDIR) => return Err(StoreError::Unsafe),
                Err(_) => return Err(StoreError::Unavailable),
            }
            let fd = open_dir(parent, name)?;
            if fchmod(&fd, Mode::RUSR | Mode::WUSR | Mode::XUSR).is_err() {
                return Err(StoreError::Unavailable);
            }
            let _ = fsync(parent);
            Ok(fd)
        }
        Err(error) => Err(error),
    }
}

fn empty_dir(fd: &OwnedFd) -> Result<bool, StoreError> {
    let mut dir = Dir::read_from(fd).map_err(|_| StoreError::Unavailable)?;
    loop {
        match dir.read() {
            None => return Ok(true),
            Some(Err(_)) => return Err(StoreError::Unavailable),
            Some(Ok(entry)) => {
                let name = entry.file_name().to_bytes();
                if name != b"." && name != b".." {
                    return Ok(false);
                }
            }
        }
    }
}

fn list_names(fd: &OwnedFd, suffix: &str) -> Result<Vec<String>, StoreError> {
    let mut dir = Dir::read_from(fd).map_err(|_| StoreError::Unavailable)?;
    let mut names = Vec::new();
    loop {
        match dir.read() {
            None => break,
            Some(Err(_)) => return Err(StoreError::Unavailable),
            Some(Ok(entry)) => {
                let raw = entry.file_name().to_bytes();
                if raw == b"." || raw == b".." {
                    continue;
                }
                let name = std::str::from_utf8(raw).map_err(|_| StoreError::Corrupt)?;
                if !name.ends_with(suffix) || name.contains('/') {
                    continue;
                }
                names.push(name.to_owned());
            }
        }
    }
    names.sort();
    Ok(names)
}

fn read_bounded_file(
    parent: &OwnedFd,
    name: &str,
    max: usize,
) -> Result<Option<Vec<u8>>, StoreError> {
    let stat = match statat(parent, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return Ok(None),
        Err(_) => return Err(StoreError::Unavailable),
    };
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_uid != geteuid().as_raw()
        || (stat.st_mode & 0o7777) != 0o600
        || stat.st_nlink != 1
    {
        return Err(StoreError::Unsafe);
    }
    if stat.st_size < 0 || stat.st_size as usize > max {
        return Err(StoreError::TooLarge);
    }
    let fd = openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|error| match error {
        Errno::NOENT => StoreError::NoHistory,
        Errno::LOOP | Errno::ISDIR | Errno::NOTDIR => StoreError::Unsafe,
        _ => StoreError::Unavailable,
    })?;
    let opened = fstat(&fd).map_err(|_| StoreError::Unavailable)?;
    if opened.st_dev != stat.st_dev || opened.st_ino != stat.st_ino {
        return Err(StoreError::Corrupt);
    }
    xattrs_are_empty(&fd)?;
    let mut file = File::from(fd);
    let mut bytes = Vec::with_capacity(opened.st_size.max(0) as usize);
    let mut buffer = [0u8; 8192];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| StoreError::Unavailable)?;
        if read == 0 {
            break;
        }
        if bytes.len().saturating_add(read) > max {
            return Err(StoreError::TooLarge);
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    let after = fstat(&file).map_err(|_| StoreError::Unavailable)?;
    if after.st_dev != opened.st_dev
        || after.st_ino != opened.st_ino
        || after.st_size != bytes.len() as i64
        || crate::linux_file_observation::stat_signature(&after)
            != crate::linux_file_observation::stat_signature(&opened)
    {
        return Err(StoreError::Corrupt);
    }
    Ok(Some(bytes))
}

fn next_temp_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        ".nko-history-tmp-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

pub(super) fn write_create_only(
    parent: &OwnedFd,
    leaf: &str,
    bytes: &[u8],
) -> Result<(), StoreError> {
    if statat(parent, leaf, AtFlags::SYMLINK_NOFOLLOW).is_ok() {
        return Err(StoreError::Corrupt);
    }
    let temp = next_temp_name();
    let fd = openat(
        parent,
        temp.as_str(),
        OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(|_| StoreError::Unavailable)?;
    let mut file = File::from(fd);
    let mut cleanup = TempGuard {
        parent,
        name: temp.clone(),
        armed: true,
    };
    #[cfg(test)]
    if FAIL_TMP_WRITE.load(Ordering::SeqCst) {
        return Err(StoreError::Unavailable);
    }
    if fchmod(&file, Mode::RUSR | Mode::WUSR).is_err()
        || file.write_all(bytes).is_err()
        || file.flush().is_err()
        || {
            #[cfg(test)]
            {
                FAIL_FSYNC.load(Ordering::SeqCst)
            }
            #[cfg(not(test))]
            {
                false
            }
        }
        || file.sync_all().is_err()
    {
        return Err(StoreError::Unavailable);
    }
    #[cfg(test)]
    if FAIL_LINK.load(Ordering::SeqCst) {
        return Err(StoreError::Unavailable);
    }
    match linkat(&file, "", parent, leaf, AtFlags::EMPTY_PATH) {
        Ok(()) => {}
        Err(Errno::EXIST) => return Err(StoreError::Corrupt),
        Err(_) => return Err(StoreError::Unavailable),
    }
    xattrs_are_empty(&file)?;
    cleanup.armed = false;
    let _ = unlinkat(parent, temp.as_str(), AtFlags::empty());
    if fsync(parent).is_err() {
        return Err(StoreError::Unavailable);
    }
    // Keep the file descriptor alive until after the link and unlink.
    drop(file);
    Ok(())
}

struct TempGuard<'a> {
    parent: &'a OwnedFd,
    name: String,
    armed: bool,
}

impl Drop for TempGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = unlinkat(self.parent, self.name.as_str(), AtFlags::empty());
        }
    }
}

pub(super) fn open_history(root: &HistoryRoot, create: bool) -> Result<Option<V1Dirs>, StoreError> {
    let history = match open_dir(&root.root_fd, "history") {
        Ok(fd) => fd,
        Err(StoreError::NoHistory) if !create => return Ok(None),
        Err(StoreError::NoHistory) => open_or_create_dir(&root.root_fd, "history")?,
        Err(error) => return Err(error),
    };
    let v1 = match open_dir(&history, "v1") {
        Ok(fd) => fd,
        Err(StoreError::NoHistory) if !create => return Ok(None),
        Err(StoreError::NoHistory) => open_or_create_dir(&history, "v1")?,
        Err(error) => return Err(error),
    };
    let paths = match open_dir(&v1, "paths") {
        Ok(fd) => fd,
        Err(StoreError::NoHistory) if !create => {
            let docs_present = open_dir(&v1, "docs").map(|_| true).unwrap_or(false);
            if docs_present && !empty_dir(&v1)? {
                return Err(StoreError::Corrupt);
            }
            return Ok(None);
        }
        Err(StoreError::NoHistory) => open_or_create_dir(&v1, "paths")?,
        Err(error) => return Err(error),
    };
    let docs = match open_dir(&v1, "docs") {
        Ok(fd) => fd,
        Err(StoreError::NoHistory) if !create => {
            if !empty_dir(&paths)? {
                return Err(StoreError::Corrupt);
            }
            return Ok(None);
        }
        Err(StoreError::NoHistory) => open_or_create_dir(&v1, "docs")?,
        Err(error) => return Err(error),
    };
    Ok(Some(V1Dirs { v1, paths, docs }))
}

pub(super) fn load_salt(
    _root: &HistoryRoot,
    dirs: Option<&V1Dirs>,
    create: bool,
) -> Result<Option<[u8; 32]>, StoreError> {
    let Some(dirs) = dirs else {
        if !create {
            return Ok(None);
        }
        return Err(StoreError::NoHistory);
    };
    match read_bounded_file(&dirs.v1, "salt", 32) {
        Ok(Some(bytes)) => {
            if bytes.len() != 32 {
                return Err(StoreError::Corrupt);
            }
            let mut salt = [0u8; 32];
            salt.copy_from_slice(&bytes);
            Ok(Some(salt))
        }
        Ok(None) => {
            let data_exists = !empty_dir(&dirs.paths)? || !empty_dir(&dirs.docs)?;
            if data_exists {
                return Err(StoreError::Corrupt);
            }
            if !create {
                return Ok(None);
            }
            let mut salt = [0u8; 32];
            let mut file = File::open("/dev/urandom").map_err(|_| StoreError::Unavailable)?;
            file.read_exact(&mut salt)
                .map_err(|_| StoreError::Unavailable)?;
            write_create_only(&dirs.v1, "salt", &salt)?;
            Ok(Some(salt))
        }
        Err(StoreError::Unsafe) => Err(StoreError::Corrupt),
        Err(error) => Err(error),
    }
}

pub(super) fn path_key(salt: &[u8; 32], target: &SelectedFileTarget) -> HistoryPathKey {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(b"nko-history-path\0");
    hasher.update(target.as_os_str().as_encoded_bytes());
    HistoryPathKey::new(hex(hasher.finalize().as_slice())).expect("hex leaf")
}

pub(super) fn doc_dir(docs: &OwnedFd, doc: &HistoryDocumentKey) -> Result<OwnedFd, StoreError> {
    open_dir(docs, doc.as_str())
}

pub(super) fn ensure_doc_dir(
    docs: &OwnedFd,
    doc: &HistoryDocumentKey,
) -> Result<OwnedFd, StoreError> {
    open_or_create_dir(docs, doc.as_str())
}

pub(super) fn ensure_state_dir(doc_fd: &OwnedFd, state: &str) -> Result<OwnedFd, StoreError> {
    open_or_create_dir(doc_fd, state)
}

pub(super) fn open_state_dir(doc_fd: &OwnedFd, state: &str) -> Result<Option<OwnedFd>, StoreError> {
    match open_dir(doc_fd, state) {
        Ok(fd) => Ok(Some(fd)),
        Err(StoreError::NoHistory) => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn read_record_file(
    dir: &OwnedFd,
    name: &str,
) -> Result<Option<(RecordMeta, Vec<u8>)>, StoreError> {
    let Some(raw) = read_bounded_file(dir, name, MAX_HISTORY_VERSION_BYTES)? else {
        return Ok(None);
    };
    decode_record(&raw).map(Some).map_err(map_codec)
}

pub(super) fn list_records(dir: &OwnedFd) -> Result<Vec<(String, RecordMeta)>, StoreError> {
    let names = list_names(dir, ".nhv")?;
    let mut records = Vec::with_capacity(names.len());
    for name in names {
        let Some((meta, _)) = read_record_file(dir, &name)? else {
            return Err(StoreError::Corrupt);
        };
        if meta.version_id.as_str() != name.trim_end_matches(".nhv") {
            return Err(StoreError::Corrupt);
        }
        records.push((name, meta));
    }
    records.sort_by_key(|(_, meta)| (meta.sequence, meta.version_id.as_str().to_owned()));
    Ok(records)
}

pub(super) fn write_record_file(
    dir: &OwnedFd,
    leaf: &str,
    meta: &RecordMeta,
    payload: &[u8],
) -> Result<(), StoreError> {
    let raw = encode_record(meta, payload).map_err(map_codec)?;
    write_create_only(dir, leaf, &raw)
}

pub(super) fn move_record(
    from: &OwnedFd,
    from_name: &str,
    to: &OwnedFd,
    to_name: &str,
) -> Result<(), StoreError> {
    if statat(to, to_name, AtFlags::SYMLINK_NOFOLLOW).is_ok() {
        return Err(StoreError::Corrupt);
    }
    renameat(from, from_name, to, to_name).map_err(|error| match error {
        Errno::NOENT => StoreError::NoHistory,
        Errno::EXIST => StoreError::Corrupt,
        _ => StoreError::Unavailable,
    })?;
    fsync(to).map_err(|_| StoreError::Unavailable)?;
    fsync(from).map_err(|_| StoreError::Unavailable)?;
    Ok(())
}

pub(super) fn delete_record(dir: &OwnedFd, name: &str) -> Result<(), StoreError> {
    match unlinkat(dir, name, AtFlags::empty()) {
        Ok(()) => {
            let _ = fsync(dir);
            Ok(())
        }
        Err(Errno::NOENT) => Err(StoreError::NoHistory),
        Err(_) => Err(StoreError::Unavailable),
    }
}

pub(super) fn binding_dir(
    paths: &OwnedFd,
    path_key: &HistoryPathKey,
    create: bool,
) -> Result<Option<OwnedFd>, StoreError> {
    if create {
        open_or_create_dir(paths, path_key.as_str()).map(Some)
    } else {
        match open_dir(paths, path_key.as_str()) {
            Ok(fd) => Ok(Some(fd)),
            Err(StoreError::NoHistory) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

pub(super) fn read_bindings(dir: &OwnedFd) -> Result<Vec<BindingMeta>, StoreError> {
    let names = list_names(dir, ".nhb")?;
    let mut out = Vec::new();
    for name in names {
        let Some(raw) = read_bounded_file(dir, &name, MAX_HISTORY_HEADER_BYTES)? else {
            return Err(StoreError::Corrupt);
        };
        let meta = decode_binding(&raw).map_err(map_codec)?;
        if meta.binding_id.as_str() != name.trim_end_matches(".nhb") {
            return Err(StoreError::Corrupt);
        }
        out.push(meta);
    }
    out.sort_by_key(|meta| meta.created_at_ms);
    Ok(out)
}

pub(super) fn write_binding(dir: &OwnedFd, meta: &BindingMeta) -> Result<(), StoreError> {
    let raw = encode_binding(meta).map_err(map_codec)?;
    write_create_only(dir, &format!("{}.nhb", meta.binding_id.as_str()), &raw)
}

fn map_codec(error: CodecError) -> StoreError {
    match error {
        CodecError::TooLarge | CodecError::HeaderTooLarge => StoreError::TooLarge,
        CodecError::Malformed | CodecError::Integrity => StoreError::Corrupt,
    }
}
