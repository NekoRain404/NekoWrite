//! Linux-only FFI helpers for the NKO-018.1 gate (std only, no Cargo deps).
//! All relative opens use openat2 with RESOLVE_BENEATH|RESOLVE_NO_SYMLINKS.

use std::ffi::{CString, c_int, c_long};
use std::io;
use std::os::raw::c_void;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::{FromRawFd, RawFd};
use std::path::{Component, Path};
use std::fs::{self, File, OpenOptions};

pub const O_RDONLY: u64 = 0o0;
pub const O_RDWR: u64 = 0o2;
pub const O_DIRECTORY: u64 = 1 << 16;
pub const O_NOFOLLOW: u64 = 1 << 17;
pub const O_CLOEXEC: u64 = 1 << 19;
pub const O_NONBLOCK: u64 = 1 << 11;
pub const O_TMPFILE: u64 = (1 << 22) | O_DIRECTORY;
pub const AT_EMPTY_PATH: c_int = 0x1000;
pub const AT_REMOVEDIR: c_int = 0x200;
pub const RESOLVE_NO_SYMLINKS: u64 = 0x04;
pub const RESOLVE_BENEATH: u64 = 0x08;
pub const SEEK_DATA: c_int = 3;
pub const SEEK_HOLE: c_int = 4;
pub const EEXIST: i32 = 17;
pub const ENXIO: i32 = 6;
pub const EINVAL: i32 = 22;
pub const ENOTSUP: i32 = 95;

const SYS_OPENAT: c_long = 257;
const SYS_OPENAT2: c_long = 437;
const SYS_GETDENTS64: c_long = 217;
const SYS_LINKAT: c_long = 265;
const SYS_UNLINKAT: c_long = 263;

#[repr(C)]
struct OpenHow {
    flags: u64,
    mode: u64,
    resolve: u64,
}

unsafe extern "C" {
    fn syscall(num: c_long, ...) -> c_long;
    fn lseek(fd: c_int, offset: i64, whence: c_int) -> i64;
    fn dup(fd: c_int) -> c_int;
    fn close(fd: c_int) -> c_int;
    #[allow(dead_code)]
    fn getpid() -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
}

fn io_err() -> io::Error {
    io::Error::last_os_error()
}

pub fn open_rel(
    base: RawFd,
    rel: &str,
    flags: u64,
    mode: u64,
) -> io::Result<File> {
    if rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|p| p == ".." || p.is_empty()) {
        return Err(io::Error::from_raw_os_error(EINVAL));
    }
    let cpath = CString::new(rel).map_err(|_| io::Error::from_raw_os_error(EINVAL))?;
    let how = OpenHow { flags, mode, resolve: RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS };
    let fd = unsafe {
        syscall(
            SYS_OPENAT2,
            base as c_long,
            cpath.as_ptr() as *const c_void,
            &how as *const OpenHow as *const c_void,
            std::mem::size_of::<OpenHow>() as c_long,
        )
    };
    if fd < 0 {
        Err(io_err())
    } else {
        Ok(unsafe { File::from_raw_fd(fd as RawFd) })
    }
}

pub fn open_tmpfile_at(dirfd: RawFd, mode: u64) -> io::Result<File> {
    let dot = CString::new(".").unwrap();
    let fd = unsafe {
        syscall(
            SYS_OPENAT,
            dirfd as c_long,
            dot.as_ptr() as *const c_void,
            (O_TMPFILE | O_RDWR | O_CLOEXEC) as c_long,
            mode as c_long,
        )
    };
    if fd < 0 {
        Err(io_err())
    } else {
        Ok(unsafe { File::from_raw_fd(fd as RawFd) })
    }
}

pub fn open_checked_dir(path: &Path) -> Result<File, io::Error> {
    if !path.is_absolute() {
        return Err(io::Error::from_raw_os_error(EINVAL));
    }
    let mut prefix = Path::new("/").to_path_buf();
    let mut last = Path::new("/").to_path_buf();
    for component in path.components() {
        match component {
            Component::RootDir => continue,
            Component::Normal(part) => {
                last = prefix.join(part);
                let meta = fs::symlink_metadata(&last)?;
                if meta.file_type().is_symlink() {
                    return Err(io::Error::from_raw_os_error(EINVAL));
                }
                prefix = last.clone();
            }
            _ => return Err(io::Error::from_raw_os_error(EINVAL)),
        }
    }
    let flags = (O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC) as i32;
    let file = OpenOptions::new().read(true).custom_flags(flags).open(&last)?;
    if !file.metadata()?.is_dir() {
        return Err(io::Error::from_raw_os_error(EINVAL));
    }
    Ok(file)
}

pub fn list_dir_names(dirfd: RawFd, cap: usize) -> io::Result<Vec<Vec<u8>>> {
    let dupfd = unsafe { dup(dirfd) };
    if dupfd < 0 {
        return Err(io_err());
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        if out.len() >= cap {
            break;
        }
        let n = unsafe {
            syscall(
                SYS_GETDENTS64,
                dupfd as c_long,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as c_long,
            )
        };
        if n < 0 {
            let err = io_err();
            unsafe { close(dupfd) };
            return Err(err);
        }
        if n == 0 {
            break;
        }
        let mut off = 0usize;
        let total = n as usize;
        while off < total && out.len() < cap {
            if off + 19 > total {
                unsafe { close(dupfd) };
                return Err(io::Error::from_raw_os_error(EINVAL));
            }
            let reclen = u16::from_ne_bytes([buf[off + 16], buf[off + 17]]) as usize;
            if reclen < 19 || off + reclen > total {
                unsafe { close(dupfd) };
                return Err(io::Error::from_raw_os_error(EINVAL));
            }
            let raw = &buf[off + 19..off + reclen];
            let name_end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
            let name = &raw[..name_end];
            if name != b"." && name != b".." {
                out.push(name.to_vec());
            }
            off += reclen;
        }
        if out.len() >= cap {
            break;
        }
    }
    unsafe { close(dupfd) };
    Ok(out)
}

pub fn linkat_empty(fd: RawFd, dirfd: RawFd, name: &str) -> io::Result<()> {
    let cname = CString::new(name).map_err(|_| io::Error::from_raw_os_error(EINVAL))?;
    let empty = CString::new("").unwrap();
    let rc = unsafe {
        syscall(
            SYS_LINKAT,
            fd as c_long,
            empty.as_ptr() as c_long,
            dirfd as c_long,
            cname.as_ptr() as c_long,
            AT_EMPTY_PATH as c_long,
        )
    };
    if rc < 0 {
        Err(io_err())
    } else {
        Ok(())
    }
}

pub fn unlink_at(dirfd: RawFd, name: &str, flags: c_int) -> io::Result<()> {
    let cname = CString::new(name).map_err(|_| io::Error::from_raw_os_error(EINVAL))?;
    let rc = unsafe {
        syscall(
            SYS_UNLINKAT,
            dirfd as c_long,
            cname.as_ptr() as c_long,
            flags as c_long,
        )
    };
    if rc < 0 {
        Err(io_err())
    } else {
        Ok(())
    }
}

pub fn detect_holes(fd: RawFd, size: u64) -> Result<bool, io::Error> {
    if size == 0 {
        return Ok(false);
    }
    let mut pos: i64 = 0;
    let end = size as i64;
    loop {
        let data = unsafe { lseek(fd, pos, SEEK_DATA) };
        if data < 0 {
            let err = io_err();
            match err.raw_os_error() {
                Some(ENXIO) => return Ok(true),
                Some(EINVAL) | Some(ENOTSUP) => return Err(err),
                _ => return Err(err),
            }
        }
        if data > pos {
            return Ok(true);
        }
        let hole = unsafe { lseek(fd, data, SEEK_HOLE) };
        if hole < 0 {
            let err = io_err();
            return Err(err);
        }
        if hole >= end {
            return Ok(false);
        }
        pos = hole;
    }
}

pub fn sparse_error_is_unsupported(err: &io::Error) -> bool {
    matches!(err.raw_os_error(), Some(EINVAL) | Some(ENOTSUP))
}

#[allow(dead_code)]
pub fn self_sigkill() {
    unsafe {
        kill(getpid(), 9);
    }
}
