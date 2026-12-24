//! Parent-directory open, safety validation and xattr enumeration.
//!
//! The parent is opened once by path with `RESOLVE_NO_SYMLINKS |
//! RESOLVE_NO_MAGICLINKS` and no fallback. Every later operation stays
//! relative to that descriptor or to a freshly re-opened descriptor whose
//! dev/ino must match.

use std::ffi::OsStr;
use std::os::fd::{AsFd, OwnedFd};

use nekooffice_storage::existing_file_replace::ExistingFileReplaceOutcome as Outcome;
use rustix::fs::{FileType, flistxattr, fstat, fstatfs, listxattr};
use rustix::io::Errno;
use rustix::process::geteuid;

use super::Env;
#[cfg(test)]
use super::OpenProbe;
#[cfg(test)]
use super::XattrQuery;
use super::mapping;

pub(super) use crate::linux_file_open::raw_openat2;

pub(super) struct ParentInfo {
    pub(super) dev: u64,
    pub(super) ino: u64,
}

#[cfg(test)]
pub(super) fn open_parent(
    path: &OsStr,
    probe: OpenProbe,
    env: &mut Env,
) -> Result<OwnedFd, Outcome> {
    let injected = env.fault(|faults| match probe {
        OpenProbe::Initial => faults.parent_open.take(),
        OpenProbe::Reverify => faults.reverify_open.take(),
        OpenProbe::Post => faults.post_reopen_parent.take(),
    });
    if let Some(error) = injected {
        return Err(mapping::parent_open_error(error));
    }
    raw_openat2(path).map_err(mapping::parent_open_error)
}

#[cfg(not(test))]
pub(super) fn open_parent(path: &OsStr, env: &mut Env) -> Result<OwnedFd, Outcome> {
    let _ = env;
    raw_openat2(path).map_err(mapping::parent_open_error)
}

pub(super) fn validate_parent(fd: &OwnedFd, env: &mut Env) -> Result<ParentInfo, Outcome> {
    #[cfg(not(test))]
    let _ = env;
    #[cfg(test)]
    if let Some(error) = env.fault(|faults| faults.parent_fstat.take()) {
        return Err(mapping::parent_fstat_error(error));
    }
    let stat = match fstat(fd) {
        Ok(stat) => stat,
        Err(error) => return Err(mapping::parent_fstat_error(error)),
    };
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
        || stat.st_uid != geteuid().as_raw()
        || (stat.st_mode & 0o022) != 0
    {
        return Err(Outcome::UnsafeParent);
    }

    let fs_type = {
        #[cfg(test)]
        {
            if let Some(injected) = env.fault(|faults| faults.parent_fstatfs.take()) {
                match injected {
                    Ok(fs_type) => fs_type,
                    Err(error) => return Err(mapping::fstatfs_error(error)),
                }
            } else {
                fstatfs(fd).map_err(mapping::fstatfs_error)?.f_type as u64
            }
        }
        #[cfg(not(test))]
        {
            fstatfs(fd).map_err(mapping::fstatfs_error)?.f_type as u64
        }
    };
    if !mapping::allowed_fs_type(fs_type) {
        return Err(Outcome::Unsupported);
    }

    let xattrs = {
        #[cfg(test)]
        {
            if let Some(query) = env.fault(|faults| faults.parent_xattr.take()) {
                match query {
                    XattrQuery::Error(error) => return Err(mapping::parent_xattr_error(error)),
                    XattrQuery::Names(raw) => XattrList::from_raw(&raw),
                }
            } else {
                fd_xattr_list(fd).map_err(mapping::parent_xattr_error)?
            }
        }
        #[cfg(not(test))]
        {
            fd_xattr_list(fd).map_err(mapping::parent_xattr_error)?
        }
    };
    // A default POSIX ACL would be inherited by temp files and could change
    // their mode/xattrs behind our back, so the parent is refused outright.
    if xattrs.overflow || xattrs.contains(b"system.posix_acl_default") {
        return Err(Outcome::UnsafeParent);
    }
    Ok(ParentInfo {
        dev: stat.st_dev,
        ino: stat.st_ino,
    })
}

pub(super) struct XattrList {
    names: Vec<Vec<u8>>,
    pub(super) overflow: bool,
}

impl XattrList {
    pub(super) fn is_empty(&self) -> bool {
        !self.overflow && self.names.is_empty()
    }

    pub(super) fn contains(&self, name: &[u8]) -> bool {
        self.names.iter().any(|entry| entry.as_slice() == name)
    }

    pub(super) fn from_raw(raw: &[u8]) -> Self {
        let names = raw
            .split(|byte| *byte == 0)
            .filter(|part| !part.is_empty())
            .map(<[u8]>::to_vec)
            .collect();
        Self {
            names,
            overflow: false,
        }
    }
}

const XATTR_BUFFER_BYTES: usize = 4096;

fn parse_xattr_list(result: Result<usize, Errno>, buffer: &[u8]) -> Result<XattrList, Errno> {
    match result {
        Ok(length) => Ok(XattrList::from_raw(&buffer[..length.min(buffer.len())])),
        // The name list did not fit; it is certainly non-empty, and for the
        // parent we must assume it could contain a default ACL.
        Err(Errno::RANGE) => Ok(XattrList {
            names: Vec::new(),
            overflow: true,
        }),
        Err(error) => Err(error),
    }
}

pub(super) fn fd_xattr_list<Fd: AsFd>(fd: Fd) -> Result<XattrList, Errno> {
    let mut buffer = [0u8; XATTR_BUFFER_BYTES];
    let result = flistxattr(fd, &mut buffer[..]);
    parse_xattr_list(result, &buffer)
}

pub(super) fn path_xattr_list(path: &OsStr) -> Result<XattrList, Errno> {
    let mut buffer = [0u8; XATTR_BUFFER_BYTES];
    let result = listxattr(path, &mut buffer[..]);
    parse_xattr_list(result, &buffer)
}
