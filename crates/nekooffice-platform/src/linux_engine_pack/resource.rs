//! Linux resource probe bound to the same immutable package root.
//!
//! The resource is opened non-blocking with no-follow/beneath resolution,
//! checked for a regular file and exact expected size, streamed into SHA-256
//! with a hard `expected + 1` bound, and only then re-verified by descriptor
//! identity and a path re-resolve. Digest comparison happens after every
//! identity, size, path and cancellation gate.

use std::fs::File;
use std::io::Read;

use nekooffice_engine_pack::{
    CancelFlag, ResourceProbeOutcome, ResourceProbeRequest, Sha256Digest,
};
use rustix::fs::fstat;
use rustix::io::Errno;
use sha2::{Digest, Sha256};

use super::LinuxEnginePackScope;
use super::Point;
use super::relative_file;
use super::seam;
use super::stat_signature::{is_regular, signature, size};

enum HashRead {
    Complete(Sha256),
    Rejected,
    Unreadable,
    Cancelled,
}

fn hash_bounded(file: &mut File, expected: u64, cancel: &CancelFlag) -> HashRead {
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    let mut total = 0u64;
    let limit = expected.saturating_add(1);
    loop {
        seam::action(Point::BeforeChunk);
        if cancel.is_cancelled() {
            return HashRead::Cancelled;
        }
        let remaining = limit.saturating_sub(total);
        if remaining == 0 {
            return HashRead::Rejected;
        }
        let chunk = remaining.min(buffer.len() as u64) as usize;
        let read = match file.read(&mut buffer[..chunk]) {
            Ok(0) => break,
            Ok(read) => read,
            Err(_) => {
                if cancel.is_cancelled() {
                    return HashRead::Cancelled;
                }
                return HashRead::Unreadable;
            }
        };
        seam::action(Point::AfterChunk);
        if cancel.is_cancelled() {
            return HashRead::Cancelled;
        }
        let Some(next) = total.checked_add(read as u64) else {
            return HashRead::Rejected;
        };
        // Any byte beyond the declared entry size is a growth/size change,
        // never a digest comparison against a mismatched stream.
        if next > expected {
            return HashRead::Rejected;
        }
        total = next;
        hasher.update(&buffer[..read]);
    }
    if cancel.is_cancelled() {
        return HashRead::Cancelled;
    }
    if total != expected {
        return HashRead::Rejected;
    }
    HashRead::Complete(hasher)
}

pub(super) fn probe(
    scope: &LinuxEnginePackScope,
    request: &ResourceProbeRequest,
    cancel: &CancelFlag,
) -> ResourceProbeOutcome {
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    let resource = request.resource();
    let relative = resource.path();
    let fd = match relative_file::open_leaf(&scope.root, relative) {
        Ok(fd) => fd,
        Err(error) => {
            if cancel.is_cancelled() {
                return ResourceProbeOutcome::Cancelled;
            }
            return map_leaf_open(error);
        }
    };
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    seam::action(Point::AfterLeafOpen);
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    let opened = match seam::errno(Point::LeafFstat, || fstat(&fd)) {
        Ok(stat) => stat,
        Err(_) => {
            if cancel.is_cancelled() {
                return ResourceProbeOutcome::Cancelled;
            }
            return ResourceProbeOutcome::Unreadable;
        }
    };
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    seam::action(Point::AfterLeafFstat);
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    if !is_regular(&opened) {
        return ResourceProbeOutcome::Rejected;
    }
    let Some(actual_size) = size(&opened) else {
        return ResourceProbeOutcome::Rejected;
    };
    let expected = resource.size();
    if actual_size != expected {
        return ResourceProbeOutcome::SizeMismatch {
            actual: actual_size,
        };
    }
    let initial_signature = signature(&opened);
    let mut file = File::from(fd);
    let hasher = match hash_bounded(&mut file, expected, cancel) {
        HashRead::Complete(hasher) => hasher,
        HashRead::Rejected => return ResourceProbeOutcome::Rejected,
        HashRead::Unreadable => return ResourceProbeOutcome::Unreadable,
        HashRead::Cancelled => return ResourceProbeOutcome::Cancelled,
    };
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    // Same-fd fstat detects in-place growth/truncation and metadata changes.
    seam::action(Point::BeforePostFstat);
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    let end = match seam::errno(Point::PostFstat, || fstat(&file)) {
        Ok(stat) => stat,
        Err(_) => {
            if cancel.is_cancelled() {
                return ResourceProbeOutcome::Cancelled;
            }
            return ResourceProbeOutcome::Unreadable;
        }
    };
    seam::action(Point::AfterPostFstat);
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    if !is_regular(&end) || signature(&end) != initial_signature {
        return ResourceProbeOutcome::Rejected;
    }
    drop(file);
    seam::action(Point::BeforeReresolve);
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    let reopened = match relative_file::reresolve_leaf(&scope.root, relative) {
        Ok(fd) => fd,
        Err(error) => {
            if cancel.is_cancelled() {
                return ResourceProbeOutcome::Cancelled;
            }
            return map_reresolve(error);
        }
    };
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    seam::action(Point::AfterReresolve);
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    let post = match seam::errno(Point::ReresolveFstat, || fstat(&reopened)) {
        Ok(stat) => stat,
        Err(_) => {
            if cancel.is_cancelled() {
                return ResourceProbeOutcome::Cancelled;
            }
            return ResourceProbeOutcome::Unreadable;
        }
    };
    seam::action(Point::AfterReresolveFstat);
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    if !is_regular(&post) || signature(&post) != initial_signature {
        return ResourceProbeOutcome::Rejected;
    }
    seam::action(Point::BeforeReturn);
    if cancel.is_cancelled() {
        return ResourceProbeOutcome::Cancelled;
    }
    let digest_array: [u8; 32] = hasher.finalize().into();
    let actual = Sha256Digest::from_bytes(digest_array);
    if &actual != resource.sha256() {
        return ResourceProbeOutcome::DigestMismatch { actual };
    }
    ResourceProbeOutcome::Match
}

pub(super) fn map_leaf_open(error: Errno) -> ResourceProbeOutcome {
    match error {
        Errno::NOENT | Errno::NOTDIR => ResourceProbeOutcome::Missing,
        // Path-shape and special-file open refusals stay explicit rejects;
        // an unlisted kernel error must fail closed as unreadable, not be
        // silently downgraded to a path-shape rejection.
        Errno::LOOP | Errno::ISDIR | Errno::NXIO | Errno::XDEV => ResourceProbeOutcome::Rejected,
        Errno::ACCESS
        | Errno::PERM
        | Errno::IO
        | Errno::NOSYS
        | Errno::INVAL
        | Errno::OPNOTSUPP => ResourceProbeOutcome::Unreadable,
        _ => ResourceProbeOutcome::Unreadable,
    }
}

pub(super) fn map_reresolve(error: Errno) -> ResourceProbeOutcome {
    match error {
        Errno::NOENT | Errno::NOTDIR | Errno::LOOP | Errno::ISDIR | Errno::NXIO | Errno::XDEV => {
            ResourceProbeOutcome::Rejected
        }
        Errno::ACCESS
        | Errno::PERM
        | Errno::IO
        | Errno::NOSYS
        | Errno::INVAL
        | Errno::OPNOTSUPP => ResourceProbeOutcome::Unreadable,
        _ => ResourceProbeOutcome::Unreadable,
    }
}
