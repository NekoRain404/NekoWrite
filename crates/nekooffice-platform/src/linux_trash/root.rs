//! Secure fd-relative primitives for the per-root `trash/v1` tree. Every
//! directory is owner-only 0700, every file owner-only 0600 with one link,
//! and any symlink, foreign owner, unexpected mode, xattr or default ACL is
//! rejected rather than repaired.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;

use nekooffice_storage::trash::{
    Digest, SourceIdentity, TrashMeta, TrashRecord, TrashView, decode_journal, encode_initial,
    encode_next,
};
use rustix::fs::{
    AtFlags, Dir, FileType, Mode, OFlags, RenameFlags, fchmod, flistxattr, fstat, fsync, mkdirat,
    openat, renameat_with, statat, unlinkat,
};
use rustix::io::Errno;
use rustix::process::geteuid;
use sha2::{Digest as ShaDigest, Sha256};

use super::TrashRefusal;
use super::fault;
use crate::linux_verified_root::trash_file::TrashRoot;

pub(super) use super::xattrs::{apply_xattrs, read_xattrs, xattrs_match};

pub(super) const MAX_JOURNAL_BYTES: u64 = 256 * 1024;
pub(super) const MAX_TRAVERSE_DEPTH: usize = 64;

pub(super) fn xattrs_empty<Fd: AsFd>(fd: Fd) -> bool {
    let mut buffer = [0u8; 4096];
    match flistxattr(fd, &mut buffer[..]) {
        Ok(0) => true,
        Ok(len) => buffer[..len.min(buffer.len())]
            .iter()
            .all(|byte| *byte == 0),
        Err(_) => false,
    }
}

pub(super) fn dir_secure(fd: &OwnedFd) -> bool {
    let Ok(stat) = fstat(fd) else {
        return false;
    };
    FileType::from_raw_mode(stat.st_mode) == FileType::Directory
        && stat.st_uid == geteuid().as_raw()
        && (stat.st_mode & 0o7777) == 0o700
        && xattrs_empty(fd)
}

pub(super) fn file_secure(fd: &OwnedFd) -> bool {
    let Ok(stat) = fstat(fd) else {
        return false;
    };
    FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
        && stat.st_uid == geteuid().as_raw()
        && (stat.st_mode & 0o7777) == 0o600
        && stat.st_nlink == 1
        && xattrs_empty(fd)
}

pub(super) fn open_dir(parent: &OwnedFd, name: &OsStr) -> Result<Option<OwnedFd>, TrashRefusal> {
    match openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => {
            if dir_secure(&fd) {
                Ok(Some(fd))
            } else {
                Err(TrashRefusal::Unsafe)
            }
        }
        Err(Errno::NOENT) => Ok(None),
        Err(Errno::LOOP | Errno::NOTDIR | Errno::ISDIR) => Err(TrashRefusal::Unsafe),
        Err(Errno::ACCESS | Errno::PERM) => Err(TrashRefusal::PermissionDenied),
        Err(_) => Err(TrashRefusal::Unavailable),
    }
}

pub(super) fn ensure_dir(parent: &OwnedFd, name: &OsStr) -> Result<OwnedFd, TrashRefusal> {
    if let Some(fd) = open_dir(parent, name)? {
        return Ok(fd);
    }
    match mkdirat(parent, name, Mode::RUSR | Mode::WUSR | Mode::XUSR) {
        Ok(()) | Err(Errno::EXIST) => {}
        Err(Errno::ACCESS | Errno::PERM | Errno::ROFS) => {
            return Err(TrashRefusal::PermissionDenied);
        }
        Err(_) => return Err(TrashRefusal::Unavailable),
    }
    let fd = open_dir(parent, name)?.ok_or(TrashRefusal::Unavailable)?;
    if fchmod(&fd, Mode::RUSR | Mode::WUSR | Mode::XUSR).is_err() || sync_fd(parent).is_err() {
        return Err(TrashRefusal::Unavailable);
    }
    Ok(fd)
}

pub(super) fn fuse_sync(fd: &impl AsFd) -> Result<(), TrashRefusal> {
    fsync(fd).map_err(|_| TrashRefusal::Unavailable)
}

pub(super) fn sync_fd(fd: &OwnedFd) -> Result<(), TrashRefusal> {
    fault::point("fsync.before")?;
    let result = fsync(fd).map_err(|_| TrashRefusal::Unavailable);
    fault::point("fsync.after")?;
    result
}

pub(super) fn root_secure(root: &TrashRoot) -> bool {
    dir_secure(root.root_fd())
}

pub(super) fn entry_dir_current(entries: &OwnedFd, id: &str, entry: &OwnedFd) -> bool {
    let Ok(fd_stat) = fstat(entry) else {
        return false;
    };
    let Ok(path_stat) = statat(entries, OsStr::new(id), AtFlags::SYMLINK_NOFOLLOW) else {
        return false;
    };
    FileType::from_raw_mode(fd_stat.st_mode) == FileType::Directory
        && fd_stat.st_dev == path_stat.st_dev
        && fd_stat.st_ino == path_stat.st_ino
        && dir_secure(entry)
}

pub(super) fn random_hex(bytes: usize) -> Result<String, TrashRefusal> {
    let mut raw = vec![0u8; bytes];
    File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut raw))
        .map_err(|_| TrashRefusal::Unavailable)?;
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes * 2);
    for byte in raw {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    Ok(out)
}

pub(super) fn source_identity(stat: &rustix::fs::Stat) -> SourceIdentity {
    let nanos = i128::from(stat.st_mtime) * 1_000_000_000 + i128::from(stat.st_mtime_nsec);
    SourceIdentity {
        dev: stat.st_dev,
        ino: stat.st_ino,
        size: stat.st_size as u64,
        mtime_nanos: nanos,
        mode: stat.st_mode & 0o7777,
    }
}

pub(super) fn read_bounded(fd: &OwnedFd, max: u64) -> Result<Vec<u8>, TrashRefusal> {
    let mut file = File::from(fd.try_clone().map_err(|_| TrashRefusal::Unavailable)?);
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = file.read(&mut buf).map_err(|_| TrashRefusal::Unavailable)?;
        if n == 0 {
            break;
        }
        if out.len() as u64 + n as u64 > max {
            return Err(TrashRefusal::Corrupt);
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

pub(super) fn hash_fd(fd: &OwnedFd) -> Result<Digest, TrashRefusal> {
    let mut file = File::from(fd.try_clone().map_err(|_| TrashRefusal::Unavailable)?);
    file.seek(SeekFrom::Start(0))
        .map_err(|_| TrashRefusal::Unavailable)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|_| TrashRefusal::Unavailable)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    file.seek(SeekFrom::Start(0))
        .map_err(|_| TrashRefusal::Unavailable)?;
    let out = hasher.finalize();
    let mut array = [0u8; 32];
    array.copy_from_slice(&out);
    Ok(Digest::from_bytes(&array))
}

pub(super) fn v1_dirs(
    root: &TrashRoot,
    create: bool,
) -> Result<(OwnedFd, OwnedFd, OwnedFd, OwnedFd), TrashRefusal> {
    if !root.is_current() {
        return Err(TrashRefusal::StaleRoot);
    }
    if !root_secure(root) {
        return Err(TrashRefusal::Unsafe);
    }
    let root_fd = root.root_fd();
    let trash = if create {
        Some(ensure_dir(root_fd, OsStr::new("trash"))?)
    } else {
        open_dir(root_fd, OsStr::new("trash"))?
    };
    let Some(trash) = trash else {
        return Err(TrashRefusal::NotFound);
    };
    let v1 = if create {
        ensure_dir(&trash, OsStr::new("v1"))?
    } else {
        open_dir(&trash, OsStr::new("v1"))?.ok_or(TrashRefusal::NotFound)?
    };
    let entries = if create {
        ensure_dir(&v1, OsStr::new("entries"))?
    } else {
        open_dir(&v1, OsStr::new("entries"))?.ok_or(TrashRefusal::NotFound)?
    };
    let staging = if create {
        ensure_dir(&v1, OsStr::new("staging"))?
    } else {
        open_dir(&v1, OsStr::new("staging"))?.ok_or(TrashRefusal::NotFound)?
    };
    if create {
        let _ = ensure_dir(&v1, OsStr::new("deleted"))?;
    } else if let Some(deleted) = open_dir(&v1, OsStr::new("deleted"))? {
        drop(deleted);
    }
    Ok((v1, entries, staging, trash))
}

pub(super) fn write_new_file(
    parent: &OwnedFd,
    name: &OsStr,
) -> Result<(OwnedFd, File), TrashRefusal> {
    fault::point("create.before")?;
    let fd = openat(
        parent,
        name,
        OFlags::WRONLY
            | OFlags::CREATE
            | OFlags::EXCL
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | OFlags::NOCTTY
            | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(|error| match error {
        Errno::EXIST => TrashRefusal::Exists,
        Errno::ACCESS | Errno::PERM | Errno::ROFS => TrashRefusal::PermissionDenied,
        _ => TrashRefusal::Unavailable,
    })?;
    if let Err(error) = fault::point("create.after") {
        let _ = unlinkat(parent, name, AtFlags::empty());
        return Err(error);
    }
    if fchmod(&fd, Mode::RUSR | Mode::WUSR).is_err() {
        let _ = unlinkat(parent, name, AtFlags::empty());
        return Err(TrashRefusal::Unavailable);
    }
    let file = match fd.try_clone() {
        Ok(clone) => File::from(clone),
        Err(_) => {
            let _ = unlinkat(parent, name, AtFlags::empty());
            return Err(TrashRefusal::Unavailable);
        }
    };
    Ok((fd, file))
}

pub(super) fn append_journal(entry_fd: &OwnedFd, line: &str) -> Result<(), TrashRefusal> {
    let fd = openat(
        entry_fd,
        "journal",
        OFlags::WRONLY
            | OFlags::APPEND
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | OFlags::NOCTTY
            | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| TrashRefusal::Unavailable)?;
    if !file_secure(&fd) {
        return Err(TrashRefusal::Unsafe);
    }
    let mut file = File::from(fd);
    fault::point("journal.write.before")?;
    std::io::Write::write_all(&mut file, line.as_bytes()).map_err(|_| TrashRefusal::Unavailable)?;
    fault::point("journal.write.after")?;
    fault::point("journal.file_fsync.before")?;
    fuse_sync(&file)?;
    fault::point("journal.file_fsync.after")?;
    fault::point("journal.dir_fsync.before")?;
    fuse_sync(entry_fd)?;
    fault::point("journal.dir_fsync.after")?;
    Ok(())
}

pub(super) fn create_initial_journal(
    entry_fd: &OwnedFd,
    meta: &TrashMeta,
    _captured: bool,
) -> Result<(), TrashRefusal> {
    let initial = encode_initial(meta).ok_or(TrashRefusal::Unavailable)?;
    let (fd, mut file) = write_new_file(entry_fd, OsStr::new("journal"))?;
    fault::point("initial_journal.write.before")?;
    std::io::Write::write_all(&mut file, initial.as_bytes())
        .map_err(|_| TrashRefusal::Unavailable)?;
    fault::point("initial_journal.write.after")?;
    fault::point("initial_journal.file_fsync.before")?;
    sync_fd(&fd)?;
    fault::point("initial_journal.file_fsync.after")?;
    fault::point("initial_journal.dir_fsync.before")?;
    sync_fd(entry_fd)?;
    fault::point("initial_journal.dir_fsync.after")?;
    Ok(())
}

pub(super) fn open_journal(entry_fd: &OwnedFd) -> Result<(OwnedFd, TrashView, u64), TrashRefusal> {
    let fd = openat(
        entry_fd,
        "journal",
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| TrashRefusal::Corrupt)?;
    if !file_secure(&fd) {
        return Err(TrashRefusal::Unsafe);
    }
    let bytes = read_bounded(&fd, MAX_JOURNAL_BYTES)?;
    let view = decode_journal(&bytes).map_err(|_| TrashRefusal::Corrupt)?;
    let lines = bytes.iter().filter(|b| **b == b'\n').count() as u64;
    Ok((fd, view, lines))
}

pub(super) fn append_record(
    entry_fd: &OwnedFd,
    view: &TrashView,
    seq: u64,
    record: &TrashRecord,
) -> Result<(), TrashRefusal> {
    // The journal is an append-only state machine: an illegal transition must
    // fail before any bytes are written so a reader never sees a valid line
    // that the state table rejects.
    let line = encode_next(view, seq, record).ok_or(TrashRefusal::Corrupt)?;
    append_journal(entry_fd, &line)
}

pub(super) fn rename_noreplace(
    from_dir: &OwnedFd,
    from: &OsStr,
    to_dir: &OwnedFd,
    to: &OsStr,
) -> Result<(), TrashRefusal> {
    fault::point("rename.before")?;
    let result = match renameat_with(from_dir, from, to_dir, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(Errno::EXIST) => Err(TrashRefusal::Exists),
        Err(Errno::XDEV) => Err(TrashRefusal::CrossDevice),
        Err(Errno::INVAL | Errno::OPNOTSUPP | Errno::NOSYS) => Err(TrashRefusal::Unsupported),
        Err(Errno::ACCESS | Errno::PERM) => Err(TrashRefusal::PermissionDenied),
        Err(_) => Err(TrashRefusal::Unavailable),
    };
    fault::point("rename.after")?;
    result
}

pub(super) fn unlink_name(parent: &OwnedFd, name: &OsStr) -> Result<(), TrashRefusal> {
    fault::point("unlink.before")?;
    let result = unlinkat(parent, name, AtFlags::empty()).map_err(|error| match error {
        Errno::NOENT => TrashRefusal::NotFound,
        Errno::ACCESS | Errno::PERM | Errno::ROFS => TrashRefusal::PermissionDenied,
        _ => TrashRefusal::Unavailable,
    });
    fault::point("unlink.after")?;
    result
}

pub(super) fn list_names(fd: &OwnedFd) -> Result<Vec<String>, TrashRefusal> {
    let mut dir = Dir::read_from(fd).map_err(|_| TrashRefusal::Unavailable)?;
    let mut names = Vec::new();
    loop {
        match dir.read() {
            None => break,
            Some(Err(_)) => return Err(TrashRefusal::Unavailable),
            Some(Ok(entry)) => {
                let raw = entry.file_name().to_bytes();
                if raw == b"." || raw == b".." {
                    continue;
                }
                let name = std::str::from_utf8(raw).map_err(|_| TrashRefusal::Corrupt)?;
                names.push(name.to_owned());
            }
        }
    }
    names.sort();
    Ok(names)
}

pub(super) fn entry_dir(entries: &OwnedFd, id: &str) -> Result<OwnedFd, TrashRefusal> {
    if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err(TrashRefusal::Unsafe);
    }
    open_dir(entries, OsStr::new(id))?.ok_or(TrashRefusal::NotFound)
}

pub(super) fn payload_path(entry_fd: &OwnedFd) -> Result<OwnedFd, TrashRefusal> {
    let fd = openat(
        entry_fd,
        "payload",
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|error| match error {
        Errno::NOENT => TrashRefusal::Corrupt,
        _ => TrashRefusal::Unavailable,
    })?;
    if !file_secure(&fd) {
        return Err(TrashRefusal::Unsafe);
    }
    Ok(fd)
}

pub(super) fn walk_dir(
    root: &OwnedFd,
    components: &[Vec<u8>],
    create: bool,
    created: &mut Vec<Vec<Vec<u8>>>,
) -> Result<OwnedFd, TrashRefusal> {
    if components.len() > MAX_TRAVERSE_DEPTH {
        return Err(TrashRefusal::Unsafe);
    }
    let mut current = root.try_clone().map_err(|_| TrashRefusal::Unavailable)?;
    let mut prefix: Vec<Vec<u8>> = Vec::new();
    for part in components {
        if part.is_empty()
            || part == b"."
            || part == b".."
            || part.contains(&b'/')
            || part.contains(&0)
        {
            return Err(TrashRefusal::Unsafe);
        }
        prefix.push(part.clone());
        let name = OsStr::from_bytes(part);
        let next = match open_dir(&current, name)? {
            Some(fd) => fd,
            None if create => {
                let fd = ensure_dir(&current, name)?;
                created.push(prefix.clone());
                fd
            }
            None => return Err(TrashRefusal::NotFound),
        };
        current = next;
    }
    Ok(current)
}

pub(super) fn relative_under_root(
    root_path: &[u8],
    target: &OsStr,
) -> Option<(Vec<Vec<u8>>, Vec<u8>)> {
    let raw = target.as_bytes();
    let trimmed = raw.strip_prefix(root_path)?;
    let trimmed = trimmed.strip_prefix(b"/")?;
    if trimmed.is_empty() {
        return None;
    }
    let mut parts: Vec<Vec<u8>> = trimmed.split(|b| *b == b'/').map(|s| s.to_vec()).collect();
    let leaf = parts.pop()?;
    if leaf.is_empty()
        || parts
            .iter()
            .any(|p| p.is_empty() || p == b"." || p == b"..")
    {
        return None;
    }
    Some((parts, leaf))
}

pub(super) fn identity_matches(stat: &rustix::fs::Stat, source: &SourceIdentity) -> bool {
    stat.st_dev == source.dev
        && stat.st_ino == source.ino
        && stat.st_size as u64 == source.size
        && i128::from(stat.st_mtime) * 1_000_000_000 + i128::from(stat.st_mtime_nsec)
            == source.mtime_nanos
        && (stat.st_mode & 0o7777) == source.mode
}

/// Open a user document (or its renamed quarantine) without following links.
/// Normal owned regular files are accepted regardless of 0644/0600-style
/// modes or user/SELinux xattrs; the caller preserves the inode identity and
/// bytes. Symlinks, special files, foreign owners and multiply-linked files
/// remain refused.
pub(super) fn open_source(
    parent: &OwnedFd,
    leaf: &[u8],
) -> Result<(OwnedFd, rustix::fs::Stat), TrashRefusal> {
    let name = OsStr::from_bytes(leaf);
    let fd = openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|error| match error {
        Errno::NOENT => TrashRefusal::NotFound,
        Errno::LOOP | Errno::ISDIR | Errno::NOTDIR => TrashRefusal::Unsafe,
        Errno::ACCESS | Errno::PERM => TrashRefusal::PermissionDenied,
        _ => TrashRefusal::Unavailable,
    })?;
    let stat = fstat(&fd).map_err(|_| TrashRefusal::Unavailable)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_uid != geteuid().as_raw()
        || stat.st_nlink != 1
    {
        return Err(TrashRefusal::Unsafe);
    }
    Ok((fd, stat))
}

/// Strict policy for files created inside the TrashRoot (payload, journal,
/// restore temporary files): owner euid, exact 0600, one link, no xattrs/ACL.
pub(super) fn open_private_file(
    parent: &OwnedFd,
    leaf: &[u8],
) -> Result<(OwnedFd, rustix::fs::Stat), TrashRefusal> {
    let (fd, stat) = open_source(parent, leaf)?;
    if !file_secure(&fd) {
        return Err(TrashRefusal::Unsafe);
    }
    Ok((fd, stat))
}

pub(super) fn path_exists_stat(
    parent: &OwnedFd,
    leaf: &[u8],
) -> Result<Option<rustix::fs::Stat>, TrashRefusal> {
    match statat(parent, OsStr::from_bytes(leaf), AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => Ok(Some(stat)),
        Err(Errno::NOENT) => Ok(None),
        Err(Errno::LOOP | Errno::NOTDIR) => Err(TrashRefusal::Unsafe),
        Err(_) => Err(TrashRefusal::Unavailable),
    }
}
