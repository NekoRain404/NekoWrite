//! Linux temporary-base selection and validation for the print seam.
//!
//! The default base is resolved once at service construction; print calls
//! never read environment variables. An injected base is validated strictly
//! and forever fails closed if it later stops matching. Once selected, an XDG
//! base is final: a later mkdirat failure returns TempUnavailable rather than
//! silently falling back to temp_dir.

use std::fmt;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rustix::fs::{FileType, Mode, OFlags, fstat, mkdirat, open};
use rustix::io::Errno;
use rustix::process::geteuid;

use crate::linux_print::TestHooks;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BaseKind {
    Private,
    Fallback,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TempBase {
    pub(crate) path: PathBuf,
    pub(crate) kind: BaseKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BaseProbe {
    Missing,
    NotDirectory,
    Symlink,
    Unreadable,
    Directory { uid: u32, mode: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TempBaseError {
    NotAbsolute,
    NotDirectory,
    Symlink,
    WrongOwner { expected: u32, actual: u32 },
    WrongMode { expected: u32, actual: u32 },
    Unavailable,
}

impl fmt::Display for TempBaseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongOwner { expected, actual } => {
                write!(formatter, "base owner is {actual}, expected {expected}")
            }
            Self::WrongMode { expected, actual } => {
                write!(
                    formatter,
                    "base mode is {actual:#o}, expected {expected:#o}"
                )
            }
            other => write!(formatter, "{other:?}"),
        }
    }
}

impl std::error::Error for TempBaseError {}

pub(crate) fn current_euid() -> u32 {
    geteuid().as_raw()
}

pub(crate) fn validate_private_stat(uid: u32, mode: u32, euid: u32) -> Result<(), TempBaseError> {
    if uid != euid {
        return Err(TempBaseError::WrongOwner {
            expected: euid,
            actual: uid,
        });
    }
    if mode & 0o7777 != 0o700 {
        return Err(TempBaseError::WrongMode {
            expected: 0o700,
            actual: mode & 0o7777,
        });
    }
    Ok(())
}

fn map_open_error(error: Errno) -> TempBaseError {
    match error {
        Errno::LOOP => TempBaseError::Symlink,
        Errno::NOENT | Errno::NOTDIR | Errno::ISDIR => TempBaseError::NotDirectory,
        _ => TempBaseError::Unavailable,
    }
}

pub(crate) fn open_base(base: &TempBase) -> Result<OwnedFd, TempBaseError> {
    if !base.path.is_absolute() {
        return Err(TempBaseError::NotAbsolute);
    }
    let fd = open(
        &base.path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(map_open_error)?;
    let stat = fstat(&fd).map_err(|_| TempBaseError::Unavailable)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
        return Err(TempBaseError::NotDirectory);
    }
    if base.kind == BaseKind::Private {
        validate_private_stat(stat.st_uid, stat.st_mode, current_euid())?;
    }
    Ok(fd)
}

pub(crate) fn validate_injected_base(path: &Path) -> Result<TempBase, TempBaseError> {
    if !path.is_absolute() {
        return Err(TempBaseError::NotAbsolute);
    }
    let base = TempBase {
        path: path.to_path_buf(),
        kind: BaseKind::Private,
    };
    let _fd = open_base(&base)?;
    Ok(base)
}

pub(crate) fn probe_base(path: &Path) -> BaseProbe {
    if !path.is_absolute() {
        return BaseProbe::Missing;
    }
    let fd = match open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::LOOP) => return BaseProbe::Symlink,
        Err(Errno::NOENT | Errno::NOTDIR | Errno::ISDIR) => return BaseProbe::NotDirectory,
        Err(_) => return BaseProbe::Unreadable,
    };
    let Ok(stat) = fstat(&fd) else {
        return BaseProbe::Unreadable;
    };
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
        return BaseProbe::NotDirectory;
    }
    BaseProbe::Directory {
        uid: stat.st_uid,
        mode: stat.st_mode & 0o7777,
    }
}

pub(crate) fn select_system_temp_base(
    xdg_runtime_dir: Option<&Path>,
    temp_dir: &Path,
    euid: u32,
    probe: &mut dyn FnMut(&Path) -> BaseProbe,
) -> Option<TempBase> {
    if let Some(xdg) = xdg_runtime_dir
        && xdg.is_absolute()
        && let BaseProbe::Directory { uid, mode } = probe(xdg)
        && validate_private_stat(uid, mode, euid).is_ok()
    {
        return Some(TempBase {
            path: xdg.to_path_buf(),
            kind: BaseKind::Private,
        });
    }
    if temp_dir.is_absolute() && matches!(probe(temp_dir), BaseProbe::Directory { .. }) {
        return Some(TempBase {
            path: temp_dir.to_path_buf(),
            kind: BaseKind::Fallback,
        });
    }
    None
}

pub(crate) fn select_system_temp_base_from_env() -> Option<TempBase> {
    let euid = current_euid();
    let xdg = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let temp_dir = std::env::temp_dir();
    select_system_temp_base(xdg.as_deref(), &temp_dir, euid, &mut probe_base)
}

const MAX_NAME_ATTEMPTS: usize = 64;
static NEXT_SERIAL: AtomicU64 = AtomicU64::new(0);

pub(super) fn create_dir(base: &OwnedFd, hooks: &TestHooks) -> Result<String, ()> {
    for attempt in 0..MAX_NAME_ATTEMPTS {
        let name = candidate_name(attempt, hooks);
        match mkdirat(base, name.as_str(), Mode::from_raw_mode(0o700)) {
            Ok(()) => return Ok(name),
            Err(Errno::EXIST) => continue,
            Err(_) => return Err(()),
        }
    }
    Err(())
}

fn candidate_name(attempt: usize, hooks: &TestHooks) -> String {
    #[cfg(not(test))]
    let _ = hooks;
    #[cfg(test)]
    if let Some(forced) = hooks.force_temp_name.as_ref()
        && (attempt == 0 || hooks.collide_all_attempts)
    {
        return forced.clone();
    }
    let serial = NEXT_SERIAL.fetch_add(1, Ordering::Relaxed);
    format!("nko-print-{}-{}-{}", std::process::id(), attempt, serial)
}
