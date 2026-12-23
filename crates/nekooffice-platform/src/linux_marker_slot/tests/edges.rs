use std::collections::VecDeque;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::symlink;

use nekooffice_storage::migration_marker::{
    MIGRATION_MARKER_LEAF, MIGRATION_MARKER_MAX_FILE_BYTES, MarkerSlotFailure,
};
use rustix::io::Errno;

use super::*;
use crate::linux_marker_slot::inspect::{InspectPoint, inspect_with, read_bounded_from};

fn marker_path(base: &std::path::Path) -> std::path::PathBuf {
    base.join(MIGRATION_MARKER_LEAF)
}

#[test]
fn bounded_read_seam_handles_exact_max_overlong_interrupt_and_errors() {
    let max = MIGRATION_MARKER_MAX_FILE_BYTES;
    let source = (0..max)
        .map(|index| (index % 251) as u8)
        .collect::<Vec<_>>();
    let mut offset = 0usize;
    let read = read_bounded_from(|buffer| {
        let remaining = source.len() - offset;
        let count = remaining.min(buffer.len());
        buffer[..count].copy_from_slice(&source[offset..offset + count]);
        offset += count;
        Ok(count)
    })
    .expect("exact MAX read");
    assert_eq!(read, source);

    let oversized = vec![1u8; max + 1];
    let mut offset = 0usize;
    assert_eq!(
        read_bounded_from(|buffer| {
            let remaining = oversized.len() - offset;
            let count = remaining.min(buffer.len());
            buffer[..count].copy_from_slice(&oversized[offset..offset + count]);
            offset += count;
            Ok(count)
        }),
        Err(MarkerSlotFailure::Oversized)
    );

    let mut events = VecDeque::from([
        Err(io::Error::new(io::ErrorKind::Interrupted, "retry")),
        Ok(1),
        Ok(0),
    ]);
    let got = read_bounded_from(|buffer| {
        let event = events.pop_front().expect("scripted read");
        if event.as_ref().is_ok_and(|count| *count == 1) {
            buffer[0] = 0x7E;
        }
        event
    })
    .expect("interrupted retry");
    assert_eq!(got, vec![0x7E]);

    assert_eq!(
        read_bounded_from(|_| Err(io::Error::other("boom"))),
        Err(MarkerSlotFailure::Unavailable)
    );
    assert_eq!(
        read_bounded_from(|_| Ok(max + 10)),
        Err(MarkerSlotFailure::Unavailable)
    );
}

#[test]
fn inspect_hook_order_is_stable_for_a_regular_marker() {
    let fixture = Fixture::new("hook-order");
    let base = fixture.base("base");
    fs::write(marker_path(&base), b"stable bytes").expect("write marker");
    let request = request_for(&base);
    let mut points = Vec::new();
    let outcome = inspect_with(
        &request,
        crate::linux_marker_slot::open::raw_openat2,
        |point| {
            points.push(point);
        },
    )
    .expect("inspect");
    assert_eq!(present_bytes(outcome), b"stable bytes".to_vec());
    assert_eq!(
        points,
        vec![
            InspectPoint::Stat,
            InspectPoint::Opened,
            InspectPoint::Verified,
            InspectPoint::Read,
        ]
    );
}

#[test]
fn replacement_between_stat_and_open_is_rejected() {
    let fixture = Fixture::new("replace-before-open");
    let base = fixture.base("base");
    let marker = marker_path(&base);
    fs::write(&marker, b"old inode bytes").expect("write marker");
    let replacement = fixture.path("replacement");
    fs::write(&replacement, b"new inode bytes").expect("write replacement");
    let moved = fixture.path("moved");
    let request = request_for(&base);
    let result = inspect_with(
        &request,
        crate::linux_marker_slot::open::raw_openat2,
        |point| {
            if point == InspectPoint::Stat {
                fs::rename(&marker, &moved).expect("move old marker");
                fs::rename(&replacement, &marker).expect("install replacement");
            }
        },
    );
    assert_eq!(result, Err(MarkerSlotFailure::Unavailable));

    let fixture = Fixture::new("swap-to-symlink");
    let base = fixture.base("base");
    let marker = marker_path(&base);
    fs::write(&marker, b"old inode bytes").expect("write marker");
    fs::write(fixture.path("target"), b"symlink target").expect("write target");
    let link = fixture.path("link-temp");
    symlink(fixture.path("target"), &link).expect("symlink temp");
    let request = request_for(&base);
    let result = inspect_with(
        &request,
        crate::linux_marker_slot::open::raw_openat2,
        |point| {
            if point == InspectPoint::Stat {
                fs::rename(&link, &marker).expect("replace marker with symlink");
            }
        },
    );
    assert_eq!(result, Err(MarkerSlotFailure::UnsafePath));
}

#[test]
fn path_dev_ino_change_after_open_and_after_read_is_rejected() {
    let fixture = Fixture::new("replace-after-open");
    let base = fixture.base("base");
    let marker = marker_path(&base);
    fs::write(&marker, b"old inode bytes").expect("write marker");
    let moved = fixture.path("moved");
    let request = request_for(&base);
    let result = inspect_with(
        &request,
        crate::linux_marker_slot::open::raw_openat2,
        |point| {
            if point == InspectPoint::Opened {
                fs::rename(&marker, &moved).expect("move opened marker");
                fs::write(&marker, b"new inode bytes").expect("install replacement");
            }
        },
    );
    assert_eq!(result, Err(MarkerSlotFailure::Unavailable));

    let fixture = Fixture::new("replace-after-read");
    let base = fixture.base("base");
    let marker = marker_path(&base);
    fs::write(&marker, b"old inode bytes").expect("write marker");
    let moved = fixture.path("moved");
    let request = request_for(&base);
    let result = inspect_with(
        &request,
        crate::linux_marker_slot::open::raw_openat2,
        |point| {
            if point == InspectPoint::Read {
                fs::rename(&marker, &moved).expect("move marker after read");
                fs::write(&marker, b"new inode bytes").expect("install replacement");
            }
        },
    );
    assert_eq!(result, Err(MarkerSlotFailure::Unavailable));
}

#[test]
fn truncation_and_growth_during_read_are_finite_failures() {
    let fixture = Fixture::new("truncate-read");
    let base = fixture.base("base");
    let marker = marker_path(&base);
    fs::write(&marker, b"ten bytes!").expect("write marker");
    let request = request_for(&base);
    let result = inspect_with(
        &request,
        crate::linux_marker_slot::open::raw_openat2,
        |point| {
            if point == InspectPoint::Verified {
                fs::write(&marker, b"").expect("truncate marker");
            }
        },
    );
    assert_eq!(result, Err(MarkerSlotFailure::Unavailable));

    let fixture = Fixture::new("grow-small");
    let base = fixture.base("base");
    let marker = marker_path(&base);
    fs::write(&marker, b"ten bytes!").expect("write marker");
    let request = request_for(&base);
    let result = inspect_with(
        &request,
        crate::linux_marker_slot::open::raw_openat2,
        |point| {
            if point == InspectPoint::Verified {
                let mut file = fs::OpenOptions::new()
                    .append(true)
                    .open(&marker)
                    .expect("open marker for append");
                file.write_all(b"!").expect("append marker");
            }
        },
    );
    assert_eq!(result, Err(MarkerSlotFailure::Unavailable));

    let fixture = Fixture::new("grow-over-max");
    let base = fixture.base("base");
    let marker = marker_path(&base);
    fs::write(&marker, b"ten bytes!").expect("write marker");
    let request = request_for(&base);
    let result = inspect_with(
        &request,
        crate::linux_marker_slot::open::raw_openat2,
        |point| {
            if point == InspectPoint::Verified {
                let mut file = fs::OpenOptions::new()
                    .append(true)
                    .open(&marker)
                    .expect("open marker for append");
                file.write_all(&vec![b'z'; MIGRATION_MARKER_MAX_FILE_BYTES + 100])
                    .expect("grow marker past MAX");
            }
        },
    );
    assert_eq!(result, Err(MarkerSlotFailure::Oversized));
}

#[test]
fn open_seam_unsupported_is_reported_without_reading_any_leaf() {
    let fixture = Fixture::new("unsupported-seam");
    let base = fixture.base("base");
    fs::write(marker_path(&base), b"would be readable").expect("write marker");
    let request = request_for(&base);
    let result = inspect_with(&request, |_| Err(Errno::NOSYS), |_| {});
    assert_eq!(result, Err(MarkerSlotFailure::Unsupported));
}
