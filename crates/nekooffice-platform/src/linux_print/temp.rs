//! Private temporary directory and copy creation for the Linux print adapter.
//!
//! All paths are created relative to an already-open base fd with `O_EXCL` /
//! `O_NOFOLLOW`; cleanup proves both directory and file identities before
//! removing anything. A cleanup failure never touches the exported source.

use std::fs::File;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, FileType, Mode, OFlags, chmod, fchmod, fstat, openat, statat, unlinkat};
use rustix::io::Errno;

use crate::linux_print::TestHooks;
use crate::linux_print::temp_base::{TempBase, current_euid, open_base};
use crate::print_service::{PrintServiceFailure, PrintTempCleanup};

const FILE_NAME: &str = "print.pdf";

pub(super) struct TempCreateError {
    pub(super) reason: PrintServiceFailure,
    pub(super) cleanup: PrintTempCleanup,
}

fn error(reason: PrintServiceFailure, cleanup: PrintTempCleanup) -> TempCreateError {
    TempCreateError { reason, cleanup }
}

fn unavailable(cleanup: PrintTempCleanup) -> TempCreateError {
    error(PrintServiceFailure::TempUnavailable, cleanup)
}

pub(super) struct TempJob {
    base: OwnedFd,
    base_path: PathBuf,
    dir: OwnedFd,
    dir_name: String,
    dir_dev: u64,
    dir_ino: u64,
    file: Option<File>,
    file_created: bool,
    file_identity: Option<(u64, u64)>,
}

impl TempJob {
    pub(super) fn file_mut(&mut self) -> &mut File {
        self.file.as_mut().expect("temporary print file")
    }

    pub(super) fn close_file(&mut self) {
        self.file.take();
    }

    fn dir_path(&self) -> PathBuf {
        self.base_path.join(&self.dir_name)
    }

    pub(super) fn path(&self) -> PathBuf {
        self.dir_path().join(FILE_NAME)
    }

    pub(super) fn cleanup(mut self, hooks: &TestHooks) -> PrintTempCleanup {
        #[cfg(not(test))]
        let _ = hooks;
        self.file.take();
        #[cfg(test)]
        {
            hooks.cancel_during_cleanup();
            hooks.before_cleanup(&self.dir_path());
        }
        if self.file_created {
            let Some((dev, ino)) = self.file_identity else {
                return PrintTempCleanup::Failed;
            };
            let Ok(stat) = statat(&self.dir, FILE_NAME, AtFlags::SYMLINK_NOFOLLOW) else {
                return PrintTempCleanup::Failed;
            };
            if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
                || stat.st_dev != dev
                || stat.st_ino != ino
            {
                return PrintTempCleanup::Failed;
            }
            #[cfg(test)]
            if hooks.fail_file_unlink {
                return PrintTempCleanup::Failed;
            }
            if unlinkat(&self.dir, FILE_NAME, AtFlags::empty()).is_err() {
                return PrintTempCleanup::Failed;
            }
        }
        let Ok(stat) = statat(
            &self.base,
            self.dir_name.as_str(),
            AtFlags::SYMLINK_NOFOLLOW,
        ) else {
            return PrintTempCleanup::Failed;
        };
        if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
            || stat.st_dev != self.dir_dev
            || stat.st_ino != self.dir_ino
        {
            return PrintTempCleanup::Failed;
        }
        #[cfg(test)]
        if hooks.fail_rmdir {
            return PrintTempCleanup::Failed;
        }
        if unlinkat(&self.base, self.dir_name.as_str(), AtFlags::REMOVEDIR).is_err() {
            return PrintTempCleanup::Failed;
        }
        PrintTempCleanup::Cleaned
    }
}

fn early_error(
    base: &OwnedFd,
    base_path: &Path,
    name: &str,
    dev: u64,
    ino: u64,
    hooks: &TestHooks,
) -> TempCreateError {
    #[cfg(not(test))]
    let _ = (base_path, hooks);
    #[cfg(test)]
    {
        hooks.cancel_during_cleanup();
        hooks.before_cleanup(&base_path.join(name));
    }
    let cleanup = match statat(base, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat)
            if FileType::from_raw_mode(stat.st_mode) == FileType::Directory
                && stat.st_dev == dev
                && stat.st_ino == ino =>
        {
            #[cfg(test)]
            let fail_rmdir = hooks.fail_rmdir;
            #[cfg(not(test))]
            let fail_rmdir = false;
            if fail_rmdir || unlinkat(base, name, AtFlags::REMOVEDIR).is_err() {
                PrintTempCleanup::Failed
            } else {
                PrintTempCleanup::Cleaned
            }
        }
        _ => PrintTempCleanup::Failed,
    };
    error(PrintServiceFailure::TempUnavailable, cleanup)
}

fn open_normal_dir(base: &OwnedFd, name: &str) -> Result<OwnedFd, Errno> {
    openat(
        base,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
}

fn job_error(job: TempJob, reason: PrintServiceFailure, hooks: &TestHooks) -> TempCreateError {
    let cleanup = job.cleanup(hooks);
    error(reason, cleanup)
}

pub(super) fn create(base: &TempBase, hooks: &TestHooks) -> Result<TempJob, TempCreateError> {
    let base_fd = match open_base(base) {
        Ok(fd) => fd,
        Err(_) => {
            return Err(unavailable(PrintTempCleanup::NotNeeded));
        }
    };
    #[cfg(test)]
    if hooks.fail_mkdir {
        return Err(unavailable(PrintTempCleanup::NotNeeded));
    }
    let name = match crate::linux_print::temp_base::create_dir(&base_fd, hooks) {
        Ok(name) => name,
        Err(()) => {
            return Err(unavailable(PrintTempCleanup::NotNeeded));
        }
    };
    #[cfg(test)]
    let fail_dir_open = hooks.fail_dir_open;
    #[cfg(not(test))]
    let fail_dir_open = false;
    let opath = if fail_dir_open {
        None
    } else {
        openat(
            &base_fd,
            name.as_str(),
            OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .ok()
    };
    let Some(opath) = opath else {
        return Err(unavailable(PrintTempCleanup::Failed));
    };
    #[cfg(test)]
    let fail_dir_fstat = hooks.fail_dir_fstat;
    #[cfg(not(test))]
    let fail_dir_fstat = false;
    let stat = if fail_dir_fstat {
        None
    } else {
        fstat(&opath).ok()
    };
    let Some(stat) = stat else {
        return Err(unavailable(PrintTempCleanup::Failed));
    };
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
        return Err(unavailable(PrintTempCleanup::Failed));
    }
    let (dir_dev, dir_ino) = (stat.st_dev, stat.st_ino);
    let early = || early_error(&base_fd, &base.path, &name, dir_dev, dir_ino, hooks);
    let dir_fd = match open_normal_dir(&base_fd, &name) {
        Ok(fd) => fd,
        Err(Errno::ACCESS | Errno::PERM) => {
            // mkdirat is subject to umask and can yield mode 000. The O_PATH
            // fd already proved dev/ino; /proc/self/fd targets that fd, not
            // the name, so this recovers the private mode without a global
            // umask change before reopening with O_NOFOLLOW and fchmod.
            if chmod(
                format!("/proc/self/fd/{}", opath.as_raw_fd()),
                Mode::from_raw_mode(0o700),
            )
            .is_err()
            {
                return Err(early());
            }
            match open_normal_dir(&base_fd, &name) {
                Ok(fd) => fd,
                Err(_) => {
                    return Err(early());
                }
            }
        }
        Err(_) => {
            return Err(early());
        }
    };
    let dir_stat_ok = matches!(
        fstat(&dir_fd),
        Ok(stat)
            if FileType::from_raw_mode(stat.st_mode) == FileType::Directory
                && stat.st_dev == dir_dev
                && stat.st_ino == dir_ino
    );
    if !dir_stat_ok {
        return Err(early());
    }
    let dir_fchmod_ok = fchmod(&dir_fd, Mode::from_raw_mode(0o700)).is_ok();
    #[cfg(test)]
    let dir_fchmod_ok = dir_fchmod_ok && !hooks.fail_dir_fchmod;
    if !dir_fchmod_ok {
        return Err(early());
    }
    let verified = matches!(
        fstat(&dir_fd),
        Ok(stat)
            if FileType::from_raw_mode(stat.st_mode) == FileType::Directory
                && stat.st_uid == current_euid()
                && stat.st_mode & 0o7777 == 0o700
    );
    if !verified {
        return Err(early());
    }
    let mut job = TempJob {
        base: base_fd,
        base_path: base.path.clone(),
        dir: dir_fd,
        dir_name: name,
        dir_dev,
        dir_ino,
        file: None,
        file_created: false,
        file_identity: None,
    };
    #[cfg(test)]
    let fail_file_open = hooks.fail_file_open;
    #[cfg(not(test))]
    let fail_file_open = false;
    let file_fd = if fail_file_open {
        None
    } else {
        openat(
            &job.dir,
            FILE_NAME,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )
        .ok()
    };
    let Some(file_fd) = file_fd else {
        return Err(job_error(job, PrintServiceFailure::TempWriteFailed, hooks));
    };
    job.file = Some(File::from(file_fd));
    job.file_created = true;
    let file_stat = match fstat(job.file.as_ref().expect("temp file")) {
        Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile => stat,
        _ => {
            return Err(job_error(job, PrintServiceFailure::TempWriteFailed, hooks));
        }
    };
    job.file_identity = Some((file_stat.st_dev, file_stat.st_ino));
    let file_fchmod_ok = fchmod(
        job.file.as_ref().expect("temp file"),
        Mode::from_raw_mode(0o600),
    )
    .is_ok();
    #[cfg(test)]
    let file_fchmod_ok = file_fchmod_ok && !hooks.fail_file_fchmod;
    if !file_fchmod_ok {
        return Err(job_error(job, PrintServiceFailure::TempWriteFailed, hooks));
    }
    let verified = matches!(
        fstat(job.file.as_ref().expect("temp file")),
        Ok(stat)
            if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile
                && stat.st_uid == current_euid()
                && stat.st_mode & 0o7777 == 0o600
    );
    if !verified {
        return Err(job_error(job, PrintServiceFailure::TempWriteFailed, hooks));
    }
    Ok(job)
}
