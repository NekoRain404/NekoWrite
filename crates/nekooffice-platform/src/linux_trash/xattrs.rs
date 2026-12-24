//! Extended attribute preservation for user source files. TrashRoot private
//! files keep the strict no-xattr policy in `root.rs`.

use std::ffi::OsStr;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;

use nekooffice_storage::trash::{PathBytes, TrashXattr};
use rustix::fs::{XattrFlags, fgetxattr, fgetxattr_query, flistxattr, flistxattr_query, fsetxattr};

use super::TrashRefusal;
use super::fault;

pub(super) const MAX_XATTR_TOTAL_BYTES: usize = 64 * 1024;

/// Read the user source's extended attributes for preservation. Private
/// TrashRoot files still use `xattrs_empty`.
pub(super) fn read_xattrs(fd: &OwnedFd) -> Result<Vec<TrashXattr>, TrashRefusal> {
    let size = flistxattr_query(fd).map_err(|_| TrashRefusal::Unavailable)?;
    if size == 0 {
        return Ok(Vec::new());
    }
    if size > MAX_XATTR_TOTAL_BYTES {
        return Err(TrashRefusal::Unsafe);
    }
    let mut list = vec![0u8; size];
    let read_len = flistxattr(fd, &mut list[..]).map_err(|_| TrashRefusal::Unavailable)?;
    let names: Vec<Vec<u8>> = list[..read_len]
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(<[u8]>::to_vec)
        .collect();
    let mut total = 0usize;
    let mut xattrs = Vec::with_capacity(names.len());
    for name in names {
        if xattrs.len() >= 64 {
            return Err(TrashRefusal::Unsafe);
        }
        let value_len =
            fgetxattr_query(fd, OsStr::from_bytes(&name)).map_err(|_| TrashRefusal::Unavailable)?;
        total = total
            .checked_add(name.len() + value_len)
            .ok_or(TrashRefusal::Unsafe)?;
        if total > MAX_XATTR_TOTAL_BYTES {
            return Err(TrashRefusal::Unsafe);
        }
        let mut value = vec![0u8; value_len];
        if value_len > 0 {
            let got_len = fgetxattr(fd, OsStr::from_bytes(&name), &mut value[..])
                .map_err(|_| TrashRefusal::Unavailable)?;
            value.truncate(got_len);
        }
        xattrs.push(TrashXattr {
            name: PathBytes::from_bytes(&name),
            value: PathBytes::from_bytes(&value),
        });
    }
    xattrs.sort_by(|left, right| left.name.0.cmp(&right.name.0));
    Ok(xattrs)
}

pub(super) fn apply_xattrs(fd: &OwnedFd, xattrs: &[TrashXattr]) -> Result<(), TrashRefusal> {
    for xattr in xattrs {
        let name = xattr.name.to_bytes().ok_or(TrashRefusal::Corrupt)?;
        let value = xattr.value.to_bytes().ok_or(TrashRefusal::Corrupt)?;
        fault::point("xattr_set.before")?;
        let result = fsetxattr(fd, OsStr::from_bytes(&name), &value, XattrFlags::empty());
        fault::point("xattr_set.after")?;
        if result.is_err() && !name.starts_with(b"security.") {
            return Err(TrashRefusal::Unavailable);
        }
    }
    Ok(())
}

pub(super) fn xattrs_match(fd: &OwnedFd, expected: &[TrashXattr], ignore_security: bool) -> bool {
    let Ok(actual) = read_xattrs(fd) else {
        return false;
    };
    let key = |xattr: &TrashXattr| {
        let name = xattr.name.to_bytes().unwrap_or_default();
        let value = xattr.value.to_bytes().unwrap_or_default();
        (name.starts_with(b"security."), name, value)
    };
    let normalize = |items: &[TrashXattr]| {
        let mut pairs: Vec<_> = items
            .iter()
            .map(key)
            .filter(|(security, _, _)| !(ignore_security && *security))
            .collect();
        pairs.sort();
        pairs
    };
    normalize(&actual) == normalize(expected)
}
