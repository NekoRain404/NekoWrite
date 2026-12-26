//! Deterministic directory ordering and bounded oversized-base behavior.
//!
//! Frozen `load_slices` order: sorted directory entries (SliceKind then filename)
//! -> entry type/name validation -> duplicate prefix -> missing base -> base raw
//! counts (an oversized base yields `LimitExceeded` for that base; in-limit base
//! counts still precede late errors) -> base count totals -> sorted byte reads.

use registry::{
    BASE_A, BASE_B, MAX_FILE_BYTES, MAX_TOTAL_BYTES, RegistryError, generate_from_root, load_slices,
};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "../build_support/message_id_registry.rs"]
mod registry;

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("nko-loc-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn base_ids(prefix: &str, count: usize) -> String {
    (0..count)
        .map(|index| format!("{prefix}{index:05}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn write_base_files(root: &Path) {
    fs::write(root.join(BASE_A), base_ids("BaseA", 285)).expect("base a");
    fs::write(root.join(BASE_B), base_ids("BaseB", 285)).expect("base b");
}

fn write_huge(path: &Path) {
    fs::write(path, vec![b'#'; MAX_FILE_BYTES + 1]).expect("huge");
}

#[test]
fn sorted_entries_make_multi_error_priority_deterministic() {
    for reverse in [false, true] {
        let temp = TempDir::new("order-utf8-huge");
        write_base_files(&temp.0);
        let bad = temp.0.join("10_bad.ids");
        let huge = temp.0.join("20_huge.ids");
        if reverse {
            write_huge(&huge);
            fs::write(&bad, [0xff, 0xfe]).expect("bad utf8");
        } else {
            fs::write(&bad, [0xff, 0xfe]).expect("bad utf8");
            write_huge(&huge);
        }
        for result in [
            load_slices(&temp.0).map(|_| ()),
            generate_from_root(&temp.0).map(|_| ()),
        ] {
            assert!(
                matches!(result, Err(RegistryError::InvalidUtf8 { file }) if file == "10_bad.ids"),
                "reverse={reverse}"
            );
        }
    }

    for reverse in [false, true] {
        let temp = TempDir::new("order-invalid-name");
        write_base_files(&temp.0);
        let malformed = temp.0.join("foo.ids");
        let bad = temp.0.join("10_bad.ids");
        let huge = temp.0.join("20_huge.ids");
        if reverse {
            write_huge(&huge);
            fs::write(&bad, [0xff, 0xfe]).expect("bad utf8");
            fs::write(&malformed, "X\n").expect("malformed name");
        } else {
            fs::write(&malformed, "X\n").expect("malformed name");
            fs::write(&bad, [0xff, 0xfe]).expect("bad utf8");
            write_huge(&huge);
        }
        assert!(
            matches!(
                load_slices(&temp.0),
                Err(RegistryError::InvalidFileName { name, .. }) if name == "foo.ids"
            ),
            "reverse={reverse}"
        );
    }
}

#[test]
fn duplicate_prefix_fields_follow_sorted_filenames() {
    assert!(registry::is_valid_slice_file_name("20_a.ids"));
    for reverse in [false, true] {
        let temp = TempDir::new("order-duplicate-prefix");
        write_base_files(&temp.0);
        let a = temp.0.join("20_a.ids");
        let b = temp.0.join("20_b.ids");
        if reverse {
            fs::write(&b, "B\n").expect("b");
            fs::write(&a, "A\n").expect("a");
        } else {
            fs::write(&a, "A\n").expect("a");
            fs::write(&b, "B\n").expect("b");
        }
        match load_slices(&temp.0) {
            Err(RegistryError::DuplicateSlicePrefix {
                prefix,
                first,
                second,
            }) => {
                assert_eq!(prefix, 20);
                assert_eq!(first, "20_a.ids");
                assert_eq!(second, "20_b.ids");
            }
            other => panic!("expected DuplicateSlicePrefix, got {other:?}"),
        }
    }
}

#[test]
fn total_budget_error_is_sorted_with_exact_fields() {
    for reverse in [false, true] {
        let temp = TempDir::new("order-total-budget");
        write_base_files(&temp.0);
        let base_bytes = fs::metadata(temp.0.join(BASE_A))
            .expect("base a meta")
            .len() as usize
            + fs::metadata(temp.0.join(BASE_B))
                .expect("base b meta")
                .len() as usize;
        let comments = "#\n".repeat(30_000);
        let mut prefixes: Vec<u32> = (10..=18).collect();
        if reverse {
            prefixes.reverse();
        }
        for prefix in prefixes {
            fs::write(temp.0.join(format!("{prefix}_comments.ids")), &comments).expect("comments");
        }
        let expected_actual = base_bytes + 9 * comments.len();
        assert!(expected_actual > MAX_TOTAL_BYTES);
        match load_slices(&temp.0) {
            Err(RegistryError::LimitExceeded {
                file,
                line,
                limit,
                actual,
            }) => {
                assert_eq!(file, None);
                assert_eq!(line, None);
                assert_eq!(limit, MAX_TOTAL_BYTES);
                assert_eq!(actual, expected_actual);
            }
            other => panic!("expected total LimitExceeded, got {other:?}"),
        }
    }
}

#[test]
fn oversized_base_returns_limit_error_without_unbounded_read() {
    let temp = TempDir::new("oversized-base");
    write_base_files(&temp.0);
    let huge_len: u64 = 1024 * 1024 * 1024;
    let huge = File::create(temp.0.join(BASE_A)).expect("create sparse base");
    huge.set_len(huge_len).expect("sparse base length");
    drop(huge);
    let expected_actual = usize::try_from(huge_len).expect("usize length");
    for result in [
        load_slices(&temp.0).map(|_| ()),
        generate_from_root(&temp.0).map(|_| ()),
    ] {
        match result {
            Err(RegistryError::LimitExceeded {
                file,
                line,
                limit,
                actual,
            }) => {
                assert_eq!(file.as_deref(), Some(BASE_A));
                assert_eq!(line, None);
                assert_eq!(limit, MAX_FILE_BYTES);
                assert_eq!(actual, expected_actual);
            }
            other => panic!("expected oversized base LimitExceeded, got {other:?}"),
        }
    }
}

#[test]
fn in_limit_base_counts_still_precede_huge_and_bad_late_files() {
    let temp = TempDir::new("order-base-count-priority");
    fs::write(temp.0.join(BASE_A), base_ids("BaseA", 284)).expect("base a");
    fs::write(temp.0.join(BASE_B), base_ids("BaseB", 285)).expect("base b");
    fs::write(temp.0.join("10_bad.ids"), [0xff, 0xfe]).expect("bad utf8");
    write_huge(&temp.0.join("20_huge.ids"));
    for result in [
        load_slices(&temp.0).map(|_| ()),
        generate_from_root(&temp.0).map(|_| ()),
    ] {
        assert!(matches!(
            result,
            Err(RegistryError::TotalBaseCount {
                expected: 570,
                actual: 569
            })
        ));
    }
}
