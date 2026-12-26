//! Contract tests for the `.ids` slice registry generator and committed baseline.

use registry::{
    BASE_A, BASE_B, Location, RegistryError, SliceFile, generate, generate_from_root, load_slices,
};
use std::collections::BTreeSet;
use std::fs;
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

fn base_slices(a_count: usize, b_count: usize) -> Vec<SliceFile> {
    vec![
        SliceFile {
            name: BASE_A.to_owned(),
            text: base_ids("BaseA", a_count),
        },
        SliceFile {
            name: BASE_B.to_owned(),
            text: base_ids("BaseB", b_count),
        },
    ]
}

fn slice(name: &str, ids: &[&str]) -> SliceFile {
    SliceFile {
        name: name.to_owned(),
        text: ids.join("\n"),
    }
}

fn with_file(mut slices: Vec<SliceFile>, file: SliceFile) -> Vec<SliceFile> {
    slices.push(file);
    slices
}

fn fixture() -> Vec<String> {
    include_str!("fixtures/base_ids_570.txt")
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn committed_base_fixture_is_exact_and_published_all_preserves_order() {
    let expected = fixture();
    assert_eq!(expected.len(), 570);
    let unique: BTreeSet<_> = expected.iter().collect();
    assert_eq!(unique.len(), 570);
    let actual: Vec<String> = nekooffice_localization::MessageId::ALL
        .iter()
        .take(570)
        .map(|id| format!("{id:?}"))
        .collect();
    assert_eq!(actual, expected);
    assert!(nekooffice_localization::MessageId::ALL.len() >= 570);
}

#[test]
fn source_base_slices_join_to_fixture_and_are_exact() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/message_id_slices");
    let a = fs::read_to_string(root.join(BASE_A)).expect("base a");
    let b = fs::read_to_string(root.join(BASE_B)).expect("base b");
    let ids: Vec<String> = a.lines().chain(b.lines()).map(str::to_owned).collect();
    assert_eq!(a.lines().count(), 285);
    assert_eq!(b.lines().count(), 285);
    assert_eq!(ids, fixture());
}

#[test]
fn numeric_prefix_sort_puts_100_after_40_and_ignores_input_order() {
    let slices = with_file(
        with_file(base_slices(285, 285), slice("100_late.ids", &["Late"])),
        slice("20_early.ids", &["Early"]),
    );
    let reversed: Vec<_> = slices.into_iter().rev().collect();
    let output = generate(&reversed).expect("valid slices");
    assert!(output.find("Early").expect("early") < output.find("Late").expect("late"));
    let again = generate(&reversed).expect("valid slices");
    assert_eq!(output, again);
}

#[test]
fn base_presence_and_counts_have_a_single_mapping() {
    assert!(matches!(
        generate(&[]),
        Err(RegistryError::MissingBase("00_base_a.ids"))
    ));
    let only_a = vec![SliceFile {
        name: BASE_A.to_owned(),
        text: base_ids("BaseA", 285),
    }];
    assert!(matches!(
        generate(&only_a),
        Err(RegistryError::MissingBase("00_base_b.ids"))
    ));
    assert!(matches!(
        generate(&base_slices(284, 285)),
        Err(RegistryError::TotalBaseCount {
            expected: 570,
            actual: 569
        })
    ));
    match generate(&base_slices(284, 286)) {
        Err(RegistryError::BaseCount {
            file,
            expected,
            actual,
        }) => {
            assert_eq!(file, BASE_A);
            assert_eq!(expected, 285);
            assert_eq!(actual, 284);
        }
        other => panic!("expected BaseCount, got {other:?}"),
    }
    match generate(&base_slices(286, 284)) {
        Err(RegistryError::BaseCount { file, actual, .. }) => {
            assert_eq!(file, BASE_A);
            assert_eq!(actual, 286);
        }
        other => panic!("expected BaseCount, got {other:?}"),
    }
}

#[test]
fn invalid_file_names_and_duplicate_prefixes_are_rejected() {
    assert!(registry::is_valid_slice_file_name("20_ok.ids"));
    for name in [
        "00_base_c.ids",
        "foo.ids",
        "20-x.ids",
        "01_x.ids",
        "020_x.ids",
        "20_X.ids",
        "20_x.txt",
        "100000000000000_x.ids",
    ] {
        let slices = with_file(base_slices(285, 285), slice(name, &["Extra"]));
        assert!(
            matches!(
                generate(&slices),
                Err(RegistryError::InvalidFileName { .. })
            ),
            "{name}"
        );
    }
    let slices = with_file(
        with_file(base_slices(285, 285), slice("20_a.ids", &["A"])),
        slice("20_b.ids", &["B"]),
    );
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::DuplicateSlicePrefix { prefix: 20, .. })
    ));
}

#[test]
fn identifiers_keywords_and_duplicates_report_precise_locations() {
    for token in ["lower", "1Start", "Has-Dash", "Ünicode", "Two Words"] {
        let slices = with_file(base_slices(285, 285), slice("20_bad.ids", &[token]));
        assert!(
            matches!(
                generate(&slices),
                Err(RegistryError::InvalidIdentifier { .. })
            ),
            "{token}"
        );
    }
    let slices = with_file(base_slices(285, 285), slice("20_keyword.ids", &["Self"]));
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::KeywordIdentifier {
            at: Location { line: 1, .. },
            ..
        })
    ));
    let long = "a".repeat(200);
    let slices = with_file(base_slices(285, 285), slice("20_long.ids", &[&long]));
    match generate(&slices) {
        Err(RegistryError::InvalidIdentifier { token, .. }) => {
            assert!(token.len() <= registry::MAX_TOKEN_PREVIEW_BYTES)
        }
        other => panic!("expected InvalidIdentifier, got {other:?}"),
    }
    let slices = with_file(
        base_slices(285, 285),
        slice("20_duplicate.ids", &["BaseA00001"]),
    );
    match generate(&slices) {
        Err(RegistryError::DuplicateIdentifier { id, first, second }) => {
            assert_eq!(id, "BaseA00001");
            assert_eq!(
                first,
                Location {
                    file: BASE_A.to_owned(),
                    line: 2
                }
            );
            assert_eq!(
                second,
                Location {
                    file: "20_duplicate.ids".to_owned(),
                    line: 1
                }
            );
        }
        other => panic!("expected DuplicateIdentifier, got {other:?}"),
    }
}

#[test]
fn empty_slice_limits_and_file_formats_are_rejected() {
    let slices = with_file(base_slices(285, 285), slice("20_empty.ids", &["# only"]));
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::EmptySlice { .. })
    ));

    let line_too_long = "A".repeat(registry::MAX_LINE_BYTES + 1);
    let slices = with_file(
        base_slices(285, 285),
        slice("20_line.ids", &[&line_too_long]),
    );
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::LimitExceeded {
            line: Some(1),
            limit: 256,
            ..
        })
    ));

    let file_too_big = "#".repeat(registry::MAX_FILE_BYTES + 1);
    let slices = with_file(
        base_slices(285, 285),
        slice("20_file.ids", &[&file_too_big]),
    );
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::LimitExceeded {
            line: None,
            limit: 65536,
            ..
        })
    ));

    let many: Vec<String> = (0..3527).map(|index| format!("Z{index}")).collect();
    let many_refs: Vec<&str> = many.iter().map(String::as_str).collect();
    let slices = with_file(base_slices(285, 285), slice("20_many.ids", &many_refs));
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::LimitExceeded { limit: 4096, .. })
    ));

    let comment_file = "#\n".repeat(30_000);
    let mut total_slices = base_slices(285, 285);
    for prefix in 10..=18 {
        total_slices.push(SliceFile {
            name: format!("{prefix}_comments.ids"),
            text: comment_file.clone(),
        });
    }
    assert!(matches!(
        generate(&total_slices),
        Err(RegistryError::LimitExceeded {
            file: None,
            line: None,
            ..
        })
    ));
}

#[test]
fn load_slices_rejects_missing_directory_bad_utf8_and_non_regular_entries() {
    let temp = TempDir::new("load-errors");
    assert!(matches!(
        load_slices(&temp.0.join("missing")),
        Err(RegistryError::MissingSlicesDir)
    ));

    let utf8 = TempDir::new("utf8");
    fs::write(utf8.0.join(BASE_A), base_ids("BaseA", 285)).expect("base a");
    fs::write(utf8.0.join(BASE_B), base_ids("BaseB", 285)).expect("base b");
    fs::write(utf8.0.join("20_bad.ids"), [0xff, 0xfe]).expect("bad utf8");
    assert!(matches!(
        load_slices(&utf8.0),
        Err(RegistryError::InvalidUtf8 { .. })
    ));

    let dir = TempDir::new("dir-entry");
    fs::create_dir(dir.0.join("20_dir.ids")).expect("dir entry");
    assert!(matches!(
        load_slices(&dir.0),
        Err(RegistryError::InvalidFileType { .. })
    ));

    #[cfg(unix)]
    {
        let link = TempDir::new("symlink");
        let root = link.0.join("ids");
        fs::create_dir(&root).expect("symlink root");
        fs::write(link.0.join("target.ids"), "Base").expect("target");
        std::os::unix::fs::symlink(link.0.join("target.ids"), root.join("20_link.ids"))
            .expect("symlink");
        assert!(matches!(
            load_slices(&root),
            Err(RegistryError::InvalidFileType { .. })
        ));
    }
}

#[test]
fn missing_directory_and_empty_directory_map_to_missing_errors() {
    let temp = TempDir::new("empty");
    assert!(matches!(
        load_slices(&temp.0),
        Err(RegistryError::MissingBase("00_base_a.ids"))
    ));
    assert!(matches!(
        generate_from_root(&temp.0),
        Err(RegistryError::MissingBase("00_base_a.ids"))
    ));
    assert!(matches!(
        load_slices(&temp.0.join("nope")),
        Err(RegistryError::MissingSlicesDir)
    ));
}

fn path_rule_for(slice_name: &str) -> String {
    format!("slice_baselines/{slice_name}.txt")
}

fn check_slice_baselines(ids_dir: &Path, fixtures_dir: &Path) -> Result<(), String> {
    let baselines_dir = fixtures_dir.join("slice_baselines");
    let mut id_files = BTreeSet::new();
    if ids_dir.exists() {
        for entry in fs::read_dir(ids_dir).map_err(|error| error.to_string())? {
            let name = entry
                .map_err(|error| error.to_string())?
                .file_name()
                .into_string()
                .map_err(|_| "non-UTF-8 id filename".to_owned())?;
            if name.ends_with(".ids") && name != BASE_A && name != BASE_B {
                id_files.insert(name);
            }
        }
    }
    let mut baselines = BTreeSet::new();
    if baselines_dir.exists() {
        for entry in fs::read_dir(&baselines_dir).map_err(|error| error.to_string())? {
            let name = entry
                .map_err(|error| error.to_string())?
                .file_name()
                .into_string()
                .map_err(|_| "non-UTF-8 baseline filename".to_owned())?;
            baselines.insert(name);
        }
    }
    for name in &id_files {
        let expected = fixtures_dir.join(path_rule_for(name));
        let baseline = fs::read_to_string(&expected)
            .map_err(|_| format!("missing baseline for {name}: {}", expected.display()))?;
        let current = fs::read_to_string(ids_dir.join(name)).map_err(|error| error.to_string())?;
        let base_lines: Vec<_> = baseline.lines().map(str::to_owned).collect();
        let current_lines: Vec<_> = current.lines().map(str::to_owned).collect();
        if current_lines.len() < base_lines.len()
            || current_lines[..base_lines.len()] != base_lines[..]
        {
            return Err(format!("slice not append-only: {name}"));
        }
    }
    for baseline in &baselines {
        let slice_name = baseline
            .strip_suffix(".txt")
            .ok_or_else(|| "bad baseline".to_owned())?;
        if !id_files.contains(slice_name) {
            return Err(format!("orphan baseline: {baseline}"));
        }
    }
    Ok(())
}

#[test]
fn workspace_slice_baselines_follow_the_path_rule() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ids = root.join("src/message_id_slices");
    let fixtures = root.join("tests/fixtures");
    check_slice_baselines(&ids, &fixtures).expect("workspace baselines");
    assert_eq!(
        path_rule_for("20_engine_startup.ids"),
        "slice_baselines/20_engine_startup.ids.txt"
    );
}

#[test]
fn append_only_contract_catches_missing_orphan_replaced_reordered_and_deleted() {
    let temp = TempDir::new("append-only");
    let ids = temp.0.join("ids");
    let fixtures = temp.0.join("fixtures");
    let baselines = fixtures.join("slice_baselines");
    fs::create_dir_all(&ids).expect("ids dir");
    fs::create_dir_all(&baselines).expect("baselines dir");
    let ids_file = ids.join("20_engine_startup.ids");
    let baseline_file = fixtures.join(path_rule_for("20_engine_startup.ids"));
    assert_eq!(baseline_file, baselines.join("20_engine_startup.ids.txt"));
    fs::write(&ids_file, "A\nB\n").expect("ids");
    fs::write(&baseline_file, "A\nB\n").expect("baseline");
    check_slice_baselines(&ids, &fixtures).expect("valid baseline");
    fs::remove_file(&baseline_file).expect("remove baseline");
    assert!(
        check_slice_baselines(&ids, &fixtures).is_err(),
        "missing baseline fixture must fail"
    );
    fs::write(&baseline_file, "A\nB\n").expect("restore baseline");
    fs::write(&ids_file, "A\nB\nC\n").expect("append");
    check_slice_baselines(&ids, &fixtures).expect("append is allowed");
    fs::write(&ids_file, "A\nX\nB\n").expect("replace");
    assert!(check_slice_baselines(&ids, &fixtures).is_err());
    fs::write(&ids_file, "B\nA\n").expect("reorder");
    assert!(check_slice_baselines(&ids, &fixtures).is_err());
    fs::write(&ids_file, "A\n").expect("delete");
    assert!(check_slice_baselines(&ids, &fixtures).is_err());
    fs::write(&ids_file, "A\nB\n").expect("restore");
    fs::write(baselines.join("30_tex_compile.ids.txt"), "X\n").expect("orphan");
    assert!(check_slice_baselines(&ids, &fixtures).is_err());
}

#[test]
fn error_order_prefers_base_counts_before_line_limits() {
    let mut a_ids: Vec<String> = (0..283).map(|index| format!("BaseA{index:05}")).collect();
    a_ids.push("A".repeat(registry::MAX_LINE_BYTES + 1));
    let slices = vec![
        SliceFile {
            name: BASE_A.to_owned(),
            text: a_ids.join("\n"),
        },
        SliceFile {
            name: BASE_B.to_owned(),
            text: base_ids("BaseB", 285),
        },
    ];
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::TotalBaseCount {
            expected: 570,
            actual: 569
        })
    ));
}

#[test]
fn missing_base_precedes_invalid_utf8_and_base_counts_precede_late_reads() {
    let missing = TempDir::new("missing-base-bad-utf8");
    fs::write(missing.0.join("20_bad.ids"), [0xff, 0xfe]).expect("bad utf8");
    assert!(matches!(
        load_slices(&missing.0),
        Err(RegistryError::MissingBase("00_base_a.ids"))
    ));
    assert!(matches!(
        generate_from_root(&missing.0),
        Err(RegistryError::MissingBase("00_base_a.ids"))
    ));

    let wrong_count = TempDir::new("base-count-before-late-read");
    fs::write(wrong_count.0.join(BASE_A), base_ids("BaseA", 284)).expect("base a");
    fs::write(wrong_count.0.join(BASE_B), base_ids("BaseB", 285)).expect("base b");
    fs::write(wrong_count.0.join("20_bad.ids"), [0xff, 0xfe]).expect("bad utf8");
    assert!(matches!(
        load_slices(&wrong_count.0),
        Err(RegistryError::TotalBaseCount {
            expected: 570,
            actual: 569
        })
    ));
}

#[test]
fn generate_rejects_duplicate_base_names_before_counting() {
    let mut slices = base_slices(285, 285);
    slices.push(SliceFile {
        name: BASE_A.to_owned(),
        text: String::new(),
    });
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::InvalidFileName { name, .. }) if name == BASE_A
    ));
}

#[test]
fn comment_and_whitespace_lines_are_subject_to_line_limit() {
    let comment = "#".repeat(registry::MAX_LINE_BYTES + 1);
    let slices = with_file(base_slices(285, 285), slice("20_comment.ids", &[&comment]));
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::LimitExceeded {
            line: Some(1),
            limit: 256,
            ..
        })
    ));

    let whitespace = " ".repeat(registry::MAX_LINE_BYTES + 1);
    let slices = with_file(
        base_slices(285, 285),
        slice("20_whitespace.ids", &[&whitespace, "ValidId"]),
    );
    assert!(matches!(
        generate(&slices),
        Err(RegistryError::LimitExceeded {
            line: Some(1),
            limit: 256,
            ..
        })
    ));
}

#[test]
fn load_slices_rejects_root_symlink_special_file_and_non_utf8_filename() {
    #[cfg(unix)]
    {
        let temp = TempDir::new("root-symlink");
        let real = temp.0.join("real");
        fs::create_dir(&real).expect("real dir");
        let link = temp.0.join("link");
        std::os::unix::fs::symlink(&real, &link).expect("root symlink");
        assert!(matches!(
            load_slices(&link),
            Err(RegistryError::InvalidFileType { .. })
        ));

        let special_dir = TempDir::new("special");
        let fifo = special_dir.0.join("20_fifo.ids");
        let status = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("run mkfifo");
        assert!(status.success(), "mkfifo failed: {status}");
        assert!(matches!(
            load_slices(&special_dir.0),
            Err(RegistryError::InvalidFileType { .. })
        ));

        use std::os::unix::ffi::OsStringExt;
        let bad_name = std::ffi::OsString::from_vec(vec![b'2', b'0', b'_', 0xff]);
        let name_dir = TempDir::new("non-utf8-name");
        fs::write(name_dir.0.join(&bad_name), "X\n").expect("bad filename");
        assert!(matches!(
            load_slices(&name_dir.0),
            Err(RegistryError::InvalidFileName { reason, .. }) if reason == "non-UTF-8 filename"
        ));
    }
}

#[test]
fn same_file_duplicate_identifier_reports_both_lines() {
    let slices = with_file(base_slices(285, 285), slice("20_dupe.ids", &["Dup", "Dup"]));
    match generate(&slices) {
        Err(RegistryError::DuplicateIdentifier { id, first, second }) => {
            assert_eq!(id, "Dup");
            assert_eq!(
                first,
                Location {
                    file: "20_dupe.ids".to_owned(),
                    line: 1
                }
            );
            assert_eq!(
                second,
                Location {
                    file: "20_dupe.ids".to_owned(),
                    line: 2
                }
            );
        }
        other => panic!("expected DuplicateIdentifier, got {other:?}"),
    }
}

#[test]
fn unreadable_file_is_io_when_permissions_enforce_it() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let temp = TempDir::new("unreadable");
        fs::write(temp.0.join(BASE_A), base_ids("BaseA", 285)).expect("base a");
        fs::write(temp.0.join(BASE_B), base_ids("BaseB", 285)).expect("base b");
        let restricted = temp.0.join("20_restricted.ids");
        fs::write(&restricted, "Restricted\n").expect("restricted");
        fs::set_permissions(&restricted, fs::Permissions::from_mode(0o000)).expect("chmod");
        if fs::read(&restricted).is_err() {
            assert!(matches!(
                load_slices(&temp.0),
                Err(RegistryError::Io { .. })
            ));
        }
        let _ = fs::set_permissions(&restricted, fs::Permissions::from_mode(0o600));
    }
}

#[test]
fn load_slices_enforces_file_and_total_byte_limits_without_unbounded_reads() {
    let temp = TempDir::new("bounded-load");
    write_base_files(&temp.0);
    let huge = temp.0.join("20_huge.ids");
    fs::write(&huge, vec![b'#'; registry::MAX_FILE_BYTES + 1]).expect("huge");
    assert!(matches!(
        load_slices(&temp.0),
        Err(RegistryError::LimitExceeded {
            file: Some(file),
            limit: 65536,
            ..
        }) if file == "20_huge.ids"
    ));
    assert!(matches!(
        generate_from_root(&temp.0),
        Err(RegistryError::LimitExceeded {
            file: Some(file),
            limit: 65536,
            ..
        }) if file == "20_huge.ids"
    ));
    fs::remove_file(&huge).expect("remove huge");

    let comments = "#\n".repeat(30_000);
    for prefix in 10..=18 {
        fs::write(temp.0.join(format!("{prefix}_comments.ids")), &comments).expect("comments");
    }
    assert!(matches!(
        load_slices(&temp.0),
        Err(RegistryError::LimitExceeded {
            file: None,
            line: None,
            limit: 524288,
            ..
        })
    ));
}

#[test]
fn base_counts_precede_base_utf8_and_utf8_uses_good_counts() {
    let wrong = TempDir::new("base-utf8-wrong-count");
    write_base_files(&wrong.0);
    let mut a = base_ids("BaseA", 283).into_bytes();
    a.extend_from_slice(b"\n\xff\n");
    fs::write(wrong.0.join(BASE_A), a).expect("bad base");
    assert!(matches!(
        load_slices(&wrong.0),
        Err(RegistryError::TotalBaseCount {
            expected: 570,
            actual: 569
        })
    ));

    let good = TempDir::new("base-utf8-good-count");
    write_base_files(&good.0);
    let mut a = base_ids("BaseA", 284).into_bytes();
    a.extend_from_slice(b"\n\xff");
    fs::write(good.0.join(BASE_A), a).expect("bad base");
    assert!(matches!(
        load_slices(&good.0),
        Err(RegistryError::InvalidUtf8 { file }) if file == BASE_A
    ));
}
