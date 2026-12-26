//! Linux manifest discovery bound to one immutable package root.

use std::fs::File;
use std::io::Read;

use nekooffice_engine_pack::{
    CancelFlag, DiscoveryOutcome, DiscoveryRequest, MAX_MANIFEST_BYTES, ManifestBytes,
};
use rustix::fs::fstat;
use rustix::io::Errno;

use super::LinuxEnginePackScope;
use super::Point;
use super::relative_file;
use super::seam;
use super::stat_signature::{is_regular, signature, size};

enum BoundedRead {
    Complete(Vec<u8>),
    TooLarge,
    Unreadable,
    Cancelled,
}

fn read_bounded(file: &mut File, initial_len: usize, cancel: &CancelFlag) -> BoundedRead {
    let mut bytes = Vec::with_capacity(initial_len.min(MAX_MANIFEST_BYTES));
    let mut buffer = [0u8; 8192];
    let mut total = 0usize;
    loop {
        seam::action(Point::BeforeChunk);
        if cancel.is_cancelled() {
            return BoundedRead::Cancelled;
        }
        let remaining = MAX_MANIFEST_BYTES.saturating_add(1).saturating_sub(total);
        if remaining == 0 {
            return BoundedRead::TooLarge;
        }
        let limit = remaining.min(buffer.len());
        let read = match file.read(&mut buffer[..limit]) {
            Ok(0) => break,
            Ok(read) => read,
            Err(_) => {
                if cancel.is_cancelled() {
                    return BoundedRead::Cancelled;
                }
                return BoundedRead::Unreadable;
            }
        };
        seam::action(Point::AfterChunk);
        if cancel.is_cancelled() {
            return BoundedRead::Cancelled;
        }
        let Some(next) = total.checked_add(read) else {
            return BoundedRead::TooLarge;
        };
        // Growth beyond the manifest limit is reported as TooLarge only;
        // in-bound growth or shrinkage is a stability failure below.
        if next > MAX_MANIFEST_BYTES {
            return BoundedRead::TooLarge;
        }
        total = next;
        bytes.extend_from_slice(&buffer[..read]);
    }
    if cancel.is_cancelled() {
        return BoundedRead::Cancelled;
    }
    BoundedRead::Complete(bytes)
}

pub(super) fn discover(
    scope: &LinuxEnginePackScope,
    request: &DiscoveryRequest,
    cancel: &CancelFlag,
) -> DiscoveryOutcome {
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    let Some(relative) = scope.relative(request.engine()) else {
        return DiscoveryOutcome::Missing;
    };
    let fd = match relative_file::open_leaf(&scope.root, relative) {
        Ok(fd) => fd,
        Err(error) => {
            if cancel.is_cancelled() {
                return DiscoveryOutcome::Cancelled;
            }
            return map_leaf_open(error);
        }
    };
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    seam::action(Point::AfterLeafOpen);
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    let opened = match seam::errno(Point::LeafFstat, || fstat(&fd)) {
        Ok(stat) => stat,
        Err(_) => {
            if cancel.is_cancelled() {
                return DiscoveryOutcome::Cancelled;
            }
            return DiscoveryOutcome::Unreadable;
        }
    };
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    seam::action(Point::AfterLeafFstat);
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    if !is_regular(&opened) {
        return DiscoveryOutcome::Unreadable;
    }
    let Some(initial_size) = size(&opened) else {
        return DiscoveryOutcome::Unreadable;
    };
    if initial_size > MAX_MANIFEST_BYTES as u64 {
        return DiscoveryOutcome::TooLarge {
            limit: MAX_MANIFEST_BYTES,
        };
    }
    let initial_signature = signature(&opened);
    let initial_len = initial_size as usize;
    let mut file = File::from(fd);
    let bytes = match read_bounded(&mut file, initial_len, cancel) {
        BoundedRead::Complete(bytes) => bytes,
        BoundedRead::TooLarge => {
            return DiscoveryOutcome::TooLarge {
                limit: MAX_MANIFEST_BYTES,
            };
        }
        BoundedRead::Unreadable => return DiscoveryOutcome::Unreadable,
        BoundedRead::Cancelled => return DiscoveryOutcome::Cancelled,
    };
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    if bytes.len() != initial_len {
        return DiscoveryOutcome::Unreadable;
    }
    let manifest = match ManifestBytes::new(bytes) {
        Ok(manifest) => manifest,
        Err(_) => {
            return DiscoveryOutcome::TooLarge {
                limit: MAX_MANIFEST_BYTES,
            };
        }
    };
    // Re-fstat the open descriptor first: same-fd metadata catches growth,
    // truncation, in-place writes and link-count changes. Path identity is
    // checked separately because a re-resolve can observe replacement.
    seam::action(Point::BeforePostFstat);
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    let end = match seam::errno(Point::PostFstat, || fstat(&file)) {
        Ok(stat) => stat,
        Err(_) => {
            if cancel.is_cancelled() {
                return DiscoveryOutcome::Cancelled;
            }
            return DiscoveryOutcome::Unreadable;
        }
    };
    seam::action(Point::AfterPostFstat);
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    if !is_regular(&end) || signature(&end) != initial_signature {
        return DiscoveryOutcome::Unreadable;
    }
    drop(file);
    seam::action(Point::BeforeReresolve);
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    let reopened = match relative_file::reresolve_leaf(&scope.root, relative) {
        Ok(fd) => fd,
        Err(_) => {
            if cancel.is_cancelled() {
                return DiscoveryOutcome::Cancelled;
            }
            return DiscoveryOutcome::Unreadable;
        }
    };
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    seam::action(Point::AfterReresolve);
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    let post = match seam::errno(Point::ReresolveFstat, || fstat(&reopened)) {
        Ok(stat) => stat,
        Err(_) => {
            if cancel.is_cancelled() {
                return DiscoveryOutcome::Cancelled;
            }
            return DiscoveryOutcome::Unreadable;
        }
    };
    seam::action(Point::AfterReresolveFstat);
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    if !is_regular(&post) || signature(&post) != initial_signature {
        return DiscoveryOutcome::Unreadable;
    }
    seam::action(Point::BeforeReturn);
    if cancel.is_cancelled() {
        return DiscoveryOutcome::Cancelled;
    }
    DiscoveryOutcome::Found(manifest)
}

pub(super) fn map_leaf_open(error: Errno) -> DiscoveryOutcome {
    match error {
        Errno::NOENT | Errno::NOTDIR => DiscoveryOutcome::Missing,
        _ => DiscoveryOutcome::Unreadable,
    }
}
