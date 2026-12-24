//! Shared Linux file identity and content hashing helpers.
//!
//! The exact identity format and SHA-256 encoding are kept here so create and
//! read-only check paths compare the same values without changing the old
//! commit adapter's behavior.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use nekooffice_storage::{Fingerprint, TargetIdentity};
use rustix::fs::Stat;
use sha2::{Digest, Sha256};

pub(crate) fn hash_file(file: &mut File) -> Result<Fingerprint, ()> {
    file.seek(SeekFrom::Start(0)).map_err(|_| ())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = file.read(&mut buffer).map_err(|_| ())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(Fingerprint(hex_encode(hasher.finalize().as_slice())))
}

pub(crate) fn stat_signature(stat: &Stat) -> String {
    format!(
        "{dev}:{ino}:{mode}:{size}:{mtime}.{mtime_nsec:09}:{ctime}.{ctime_nsec:09}",
        dev = stat.st_dev,
        ino = stat.st_ino,
        mode = stat.st_mode,
        size = stat.st_size,
        mtime = stat.st_mtime,
        mtime_nsec = stat.st_mtime_nsec,
        ctime = stat.st_ctime,
        ctime_nsec = stat.st_ctime_nsec,
    )
}

pub(crate) fn target_identity(stat: &Stat) -> TargetIdentity {
    TargetIdentity(format!("linux:{}", stat_signature(stat)))
}

pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}
