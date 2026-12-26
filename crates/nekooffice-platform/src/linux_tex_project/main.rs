//! Read-only main-file resolution relative to an expected root/file identity.

use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;

use nekooffice_storage::Fingerprint;
use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::selected_file::CreatedFileBaseline;
use nekooffice_storage::tex_project::{
    TEX_PROJECT_MAX_MAIN_BYTES, TexProjectMainBytes, TexProjectMainFile, TexProjectMainOutcome,
    TexProjectMainRefusal, TexProjectMainRequest,
};
use rustix::fs::{FileType, Mode, OFlags, ResolveFlags, fstat, openat2};
use sha2::{Digest, Sha256};

use super::config::signature_string;
use super::fault::{Fault, action, errno as fault_errno};
use super::mapping::{identity_of, is_regular, main_open, main_reresolve, main_root_open};
use super::open::open_project_root;
use crate::linux_file_observation::{hex_encode, target_identity};

macro_rules! boundary {
    ($point:ident, $cancel:ident, $returned:expr) => {{
        action(Fault::$point);
        if $cancel.is_cancelled() {
            return $returned;
        }
    }};
}

enum ReadOutcome {
    Complete {
        bytes: Vec<u8>,
        content: Fingerprint,
    },
    TooLarge,
    Cancelled,
    Unavailable,
}

fn read_main_bytes(file: &mut File, initial_len: usize, cancel: &CancelFlag) -> ReadOutcome {
    let mut bytes = Vec::with_capacity(initial_len.min(TEX_PROJECT_MAX_MAIN_BYTES));
    let mut buffer = [0u8; 16_384];
    let mut total = 0usize;
    let mut hasher = Sha256::new();
    loop {
        if cancel.is_cancelled() {
            return ReadOutcome::Cancelled;
        }
        let remaining = TEX_PROJECT_MAX_MAIN_BYTES
            .saturating_add(1)
            .saturating_sub(total);
        if remaining == 0 {
            return ReadOutcome::TooLarge;
        }
        let limit = remaining.min(buffer.len());
        match file.read(&mut buffer[..limit]) {
            Ok(0) => break,
            Ok(read) => {
                if cancel.is_cancelled() {
                    return ReadOutcome::Cancelled;
                }
                // Only hash bytes accepted under the size/cancel gates; an
                // over-limit read is refused before hashing or retaining it.
                total = match total.checked_add(read) {
                    Some(next) if next <= TEX_PROJECT_MAX_MAIN_BYTES => next,
                    _ => return ReadOutcome::TooLarge,
                };
                hasher.update(&buffer[..read]);
                bytes.extend_from_slice(&buffer[..read]);
            }
            Err(_) => return ReadOutcome::Unavailable,
        }
    }
    if cancel.is_cancelled() {
        return ReadOutcome::Cancelled;
    }
    ReadOutcome::Complete {
        bytes,
        content: Fingerprint(hex_encode(hasher.finalize().as_slice())),
    }
}

fn refused(refusal: TexProjectMainRefusal) -> TexProjectMainOutcome {
    TexProjectMainOutcome::Refused(refusal)
}

pub(super) fn read_main(
    request: &TexProjectMainRequest,
    cancel: &CancelFlag,
) -> TexProjectMainOutcome {
    if cancel.is_cancelled() {
        return refused(TexProjectMainRefusal::Cancelled);
    }
    let root_fd: OwnedFd = match fault_errno(Fault::MainRootOpen, || {
        open_project_root(request.root().as_os_str())
    }) {
        Ok(fd) => fd,
        Err(error) => return refused(main_root_open(error)),
    };
    boundary!(
        MainRootAfterOpen,
        cancel,
        refused(TexProjectMainRefusal::Cancelled)
    );
    let root_stat = match fault_errno(Fault::MainRootFstatStart, || fstat(&root_fd)) {
        Ok(stat) => stat,
        Err(_) => return refused(TexProjectMainRefusal::Unavailable),
    };
    boundary!(
        MainRootFstatStart,
        cancel,
        refused(TexProjectMainRefusal::Cancelled)
    );
    if identity_of(&root_stat) != request.expected_root() {
        return refused(TexProjectMainRefusal::RootChanged);
    }
    let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
    let fd = match fault_errno(Fault::MainOpen, || {
        openat2(
            &root_fd,
            request.relative().as_str(),
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::NOFOLLOW,
            Mode::empty(),
            resolve,
        )
    }) {
        Ok(fd) => fd,
        Err(error) => return refused(main_open(error)),
    };
    boundary!(
        MainAfterOpen,
        cancel,
        refused(TexProjectMainRefusal::Cancelled)
    );
    let mut file = File::from(fd);
    let opened = match fault_errno(Fault::MainFstatStart, || fstat(&file)) {
        Ok(stat) => stat,
        Err(_) => return refused(TexProjectMainRefusal::Unavailable),
    };
    boundary!(
        MainFstatStart,
        cancel,
        refused(TexProjectMainRefusal::Cancelled)
    );
    if !is_regular(&opened) {
        return refused(TexProjectMainRefusal::MainNotRegular);
    }
    if opened.st_size < 0 {
        return refused(TexProjectMainRefusal::Changed);
    }
    let actual_size = opened.st_size as u64;
    if request.expected_size() > TEX_PROJECT_MAX_MAIN_BYTES as u64
        || actual_size > TEX_PROJECT_MAX_MAIN_BYTES as u64
    {
        return refused(TexProjectMainRefusal::MainTooLarge);
    }
    if actual_size != request.expected_size() {
        return refused(TexProjectMainRefusal::Changed);
    }
    if signature_string(&opened) != request.expected_signature().as_str() {
        return refused(TexProjectMainRefusal::Changed);
    }
    let start_sig = signature_string(&opened);
    let start_nlink = opened.st_nlink;
    let start_dev = opened.st_dev;
    let start_ino = opened.st_ino;
    let initial_len = actual_size as usize;
    boundary!(
        MainBeforeRead,
        cancel,
        refused(TexProjectMainRefusal::Cancelled)
    );
    let (bytes, content) = match read_main_bytes(&mut file, initial_len, cancel) {
        ReadOutcome::Complete { bytes, content } => (bytes, content),
        ReadOutcome::TooLarge => return refused(TexProjectMainRefusal::MainTooLarge),
        ReadOutcome::Cancelled => return refused(TexProjectMainRefusal::Cancelled),
        ReadOutcome::Unavailable => return refused(TexProjectMainRefusal::Unavailable),
    };
    if cancel.is_cancelled() {
        return refused(TexProjectMainRefusal::Cancelled);
    }
    if bytes.len() as u64 != actual_size || bytes.len() as u64 != request.expected_size() {
        return refused(TexProjectMainRefusal::Changed);
    }
    let end = match fault_errno(Fault::MainFstatEnd, || fstat(&file)) {
        Ok(stat) => stat,
        Err(_) => return refused(TexProjectMainRefusal::Unavailable),
    };
    boundary!(
        MainFstatEnd,
        cancel,
        refused(TexProjectMainRefusal::Cancelled)
    );
    if !is_regular(&end) {
        return refused(TexProjectMainRefusal::MainNotRegular);
    }
    if end.st_dev != start_dev
        || end.st_ino != start_ino
        || end.st_nlink != start_nlink
        || signature_string(&end) != start_sig
    {
        return refused(TexProjectMainRefusal::Changed);
    }
    drop(file);
    action(Fault::MainBeforeReresolve);
    let reopen = match fault_errno(Fault::MainReresolve, || {
        openat2(
            &root_fd,
            request.relative().as_str(),
            OFlags::PATH | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
            resolve,
        )
    }) {
        Ok(fd) => fd,
        Err(error) => return refused(main_reresolve(error)),
    };
    boundary!(
        MainReresolve,
        cancel,
        refused(TexProjectMainRefusal::Cancelled)
    );
    let reopen_stat = match fault_errno(Fault::MainReresolveFstat, || fstat(&reopen)) {
        Ok(stat) => stat,
        Err(_) => return refused(TexProjectMainRefusal::Unavailable),
    };
    boundary!(
        MainReresolveFstat,
        cancel,
        refused(TexProjectMainRefusal::Cancelled)
    );
    match FileType::from_raw_mode(reopen_stat.st_mode) {
        FileType::RegularFile => {}
        _ => return refused(TexProjectMainRefusal::MainUnsafe),
    }
    if reopen_stat.st_dev != start_dev
        || reopen_stat.st_ino != start_ino
        || reopen_stat.st_nlink != start_nlink
        || signature_string(&reopen_stat) != start_sig
    {
        return refused(TexProjectMainRefusal::Changed);
    }
    let final_root = match fault_errno(Fault::MainRootFstatEnd, || fstat(&root_fd)) {
        Ok(stat) => stat,
        Err(_) => return refused(TexProjectMainRefusal::Unavailable),
    };
    boundary!(
        MainRootFstatEnd,
        cancel,
        refused(TexProjectMainRefusal::Cancelled)
    );
    if identity_of(&final_root) != request.expected_root() {
        return refused(TexProjectMainRefusal::Changed);
    }
    // Only a fully verified, still-matching observation may mint the baseline
    // that bound Save later compares against.
    let bytes = match TexProjectMainBytes::new(bytes) {
        Ok(bytes) => bytes,
        Err(_) => return refused(TexProjectMainRefusal::Unavailable),
    };
    let baseline = match CreatedFileBaseline::new(target_identity(&reopen_stat), content) {
        Ok(baseline) => baseline,
        Err(_) => return refused(TexProjectMainRefusal::Unavailable),
    };
    TexProjectMainOutcome::Main(TexProjectMainFile::new(bytes, baseline))
}
