use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_platform::LinuxCreateTargetError::{
    InvalidLeafName, ParentUnavailable, RootUnavailable,
};
use nekooffice_platform::{LinuxCreateTargetError, LinuxFileCommitPort, bind_new_file};
use nekooffice_storage::paths::RelativeFilePath;
use nekooffice_storage::{
    AttemptId, Baseline, Candidate, CommitAttempt, CommitOutcome, CommitRequest, RefusalReason,
};

const HELLO: &[u8] = b"hello linux create target\n";

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    base: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        fs::create_dir_all(&tmp).expect("create target tmpdir");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let base = tmp.join(format!(
            "nko-create-target-{label}-{}-{nanos}-{serial}",
            std::process::id()
        ));
        fs::create_dir(&base).expect("create fixture directory");
        Self { base }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.base.join(relative)
    }

    fn dir(&self, relative: &str) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(&path).expect("create fixture subdirectory");
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn entry_names(directory: &Path) -> Vec<String> {
    let mut names = fs::read_dir(directory)
        .expect("read fixture directory")
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect::<Vec<_>>();
    names.sort();
    names
}

fn relative(target: &str) -> RelativeFilePath {
    RelativeFilePath::new(target).expect("valid relative target")
}

fn try_bind(
    root: &Path,
    target: &RelativeFilePath,
) -> Result<LinuxFileCommitPort, LinuxCreateTargetError> {
    let handle = File::open(root).expect("open authorized root handle");
    bind_new_file(handle, target)
}

fn bind(root: &Path, target: &RelativeFilePath) -> LinuxFileCommitPort {
    try_bind(root, target).expect("bind new-file commit port")
}

fn bind_error(root: &Path, target: &str) -> LinuxCreateTargetError {
    match try_bind(root, &relative(target)) {
        Err(error) => error,
        Ok(_) => panic!("binding unexpectedly succeeded for {target:?}"),
    }
}

fn bind_handle_error(handle: File, target: &str) -> LinuxCreateTargetError {
    match bind_new_file(handle, &relative(target)) {
        Err(error) => error,
        Ok(_) => panic!("binding unexpectedly succeeded for {target:?}"),
    }
}

fn request(id: &str, bytes: &[u8]) -> CommitRequest {
    CommitRequest {
        attempt: AttemptId(id.to_owned()),
        baseline: Baseline::Absent,
        lease: None,
        candidate: Candidate(bytes.to_vec()),
    }
}

#[test]
fn bind_new_file_commits_under_nested_chinese_parent() {
    let fixture = Fixture::new("nested-chinese");
    let vault = fixture.dir("vault");
    let parent = fixture.dir("vault/笔记/子目录");
    let mut port = bind(&vault, &relative("笔记/子目录/报告 中文.md"));

    let attempt = CommitAttempt::execute(request("attempt-nested", HELLO), &mut port, || false);

    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Committed(_))
    ));
    assert_eq!(
        fs::read(parent.join("报告 中文.md")).expect("read committed file"),
        HELLO
    );
    assert_eq!(entry_names(&parent), vec!["报告 中文.md"]);
    assert_eq!(entry_names(&vault), vec!["笔记"]);
}

#[test]
fn root_level_target_continues_through_from_directory() {
    let fixture = Fixture::new("root-level");
    let vault = fixture.dir("vault");
    let mut port = bind(&vault, &relative("顶层 报告.md"));

    let attempt = CommitAttempt::execute(request("attempt-root-level", HELLO), &mut port, || false);

    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Committed(_))
    ));
    assert_eq!(
        fs::read(vault.join("顶层 报告.md")).expect("read root-level target"),
        HELLO
    );
    assert_eq!(entry_names(&vault), vec!["顶层 报告.md"]);
}

#[test]
fn invalid_relative_targets_are_rejected_before_binding() {
    let fixture = Fixture::new("invalid-targets");
    let vault = fixture.dir("vault");
    for invalid in [
        "",
        "/",
        "/note.md",
        "note.md/",
        "a//b.md",
        ".",
        "..",
        "./note.md",
        "a/./b.md",
        "a/../b.md",
        "a/..",
        "笔记//报告.md",
        "笔记/../报告.md",
        "note\0.md",
    ] {
        assert!(RelativeFilePath::new(invalid).is_err(), "{invalid:?}");
    }
    assert!(entry_names(&vault).is_empty());
}

#[test]
fn bind_rejects_intermediate_symlink_parent_component() {
    let fixture = Fixture::new("intermediate-symlink");
    let vault = fixture.dir("vault");
    let real = fixture.dir("vault/real/child");
    symlink("real", vault.join("mid")).expect("create intermediate symlink");

    assert_eq!(bind_error(&vault, "mid/child/note.md"), ParentUnavailable);
    assert!(try_bind(&vault, &relative("real/child/note.md")).is_ok());
    assert!(!real.join("note.md").exists());
    assert_eq!(entry_names(&vault), vec!["mid", "real"]);
}

#[test]
fn bind_rejects_terminal_symlink_parent_component() {
    let fixture = Fixture::new("terminal-symlink");
    let vault = fixture.dir("vault");
    let real = fixture.dir("vault/real/child");
    symlink("real/child", vault.join("链接")).expect("create terminal symlink");

    assert_eq!(bind_error(&vault, "链接/报告.md"), ParentUnavailable);
    assert!(try_bind(&vault, &relative("real/child/报告.md")).is_ok());
    assert!(!real.join("报告.md").exists());
    assert_eq!(entry_names(&vault), vec!["real", "链接"]);
}

#[test]
fn bind_rejects_file_masquerading_as_parent() {
    let fixture = Fixture::new("file-parent");
    let vault = fixture.dir("vault");
    let block = vault.join("plain");
    fs::write(&block, b"not a directory\n").expect("write plain file");
    let wrap = fixture.dir("vault/wrap");
    let nested_block = wrap.join("plain");
    fs::write(&nested_block, b"also not a directory\n").expect("write nested plain file");

    assert_eq!(bind_error(&vault, "plain/note.md"), ParentUnavailable);
    assert_eq!(
        bind_error(&vault, "plain/deeper/note.md"),
        ParentUnavailable
    );
    assert_eq!(bind_error(&vault, "wrap/plain/note.md"), ParentUnavailable);
    assert_eq!(
        fs::read(&block).expect("read plain file"),
        b"not a directory\n"
    );
    assert_eq!(
        fs::read(&nested_block).expect("read nested plain file"),
        b"also not a directory\n"
    );
    assert_eq!(entry_names(&vault), vec!["plain", "wrap"]);
    assert_eq!(entry_names(&wrap), vec!["plain"]);
}

#[test]
fn bind_rejects_missing_parent_without_creating_directories() {
    let fixture = Fixture::new("missing-parent");
    let vault = fixture.dir("vault");
    let existing = fixture.dir("vault/existing");

    assert_eq!(bind_error(&vault, "missing/note.md"), ParentUnavailable);
    assert_eq!(
        bind_error(&vault, "existing/deeper/note.md"),
        ParentUnavailable
    );
    assert!(!vault.join("missing").exists());
    assert!(!existing.join("deeper").exists());
    assert_eq!(entry_names(&vault), vec!["existing"]);
    assert!(entry_names(&existing).is_empty());
}

#[test]
fn non_directory_root_handle_is_rejected() {
    let fixture = Fixture::new("root-handle");
    let plain = fixture.path("plain");
    fs::write(&plain, b"plain\n").expect("write plain file");

    let handle = File::open(&plain).expect("open plain file");
    assert_eq!(bind_handle_error(handle, "sub/note.md"), RootUnavailable);
    let handle = File::open(&plain).expect("open plain file");
    assert_eq!(bind_handle_error(handle, "note.md"), RootUnavailable);
    assert_eq!(fs::read(&plain).expect("read plain file"), b"plain\n");
    assert_eq!(entry_names(&fixture.base), vec!["plain"]);
}

#[test]
fn leaf_name_continues_through_from_directory_validation() {
    let fixture = Fixture::new("leaf-validation");
    let vault = fixture.dir("vault");
    let parent = fixture.dir("vault/work");
    let long_leaf = "x".repeat(256);

    assert_eq!(bind_error(&vault, &long_leaf), InvalidLeafName);
    assert_eq!(
        bind_error(&vault, &format!("work/{long_leaf}")),
        InvalidLeafName
    );
    assert!(entry_names(&parent).is_empty());
    assert_eq!(entry_names(&vault), vec!["work"]);

    let max_leaf = "y".repeat(255);
    let mut port = bind(&vault, &relative(&max_leaf));
    let attempt = CommitAttempt::execute(request("attempt-max-leaf", HELLO), &mut port, || false);
    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Committed(_))
    ));
    assert_eq!(
        fs::read(vault.join(&max_leaf)).expect("read max-name target"),
        HELLO
    );
    assert!(entry_names(&vault).contains(&max_leaf));
}

#[test]
fn existing_leaf_same_name_is_not_overwritten() {
    let fixture = Fixture::new("existing-leaf");
    let vault = fixture.dir("vault");
    let parent = fixture.dir("vault/笔记");
    let existing = parent.join("报告 中文.md");
    fs::write(&existing, b"original\n").expect("write existing leaf");
    let mut port = bind(&vault, &relative("笔记/报告 中文.md"));

    let attempt = CommitAttempt::execute(request("attempt-existing", HELLO), &mut port, || false);

    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::NotPublished(RefusalReason::AlreadyExists))
    ));
    assert_eq!(
        fs::read(&existing).expect("read existing leaf"),
        b"original\n"
    );
    assert_eq!(entry_names(&parent), vec!["报告 中文.md"]);
}

#[test]
fn leaf_symlink_is_not_followed_or_overwritten() {
    let fixture = Fixture::new("leaf-symlink");
    let vault = fixture.dir("vault");
    let parent = fixture.dir("vault/work");
    let victim = fixture.path("victim.txt");
    fs::write(&victim, b"victim\n").expect("write victim");
    let leaf = parent.join("note.md");
    symlink(&victim, &leaf).expect("create leaf symlink");
    let mut port = bind(&vault, &relative("work/note.md"));

    let attempt =
        CommitAttempt::execute(request("attempt-leaf-symlink", HELLO), &mut port, || false);

    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::NotPublished(RefusalReason::TargetUnreadable))
    ));
    assert_eq!(fs::read(&victim).expect("read victim"), b"victim\n");
    assert!(
        fs::symlink_metadata(&leaf)
            .expect("leaf metadata")
            .file_type()
            .is_symlink()
    );
    assert_eq!(entry_names(&parent), vec!["note.md"]);
}

#[test]
fn renamed_bound_parent_does_not_redirect_commit() {
    let fixture = Fixture::new("rename-parent");
    let vault = fixture.dir("vault");
    fixture.dir("vault/work/sub");
    let mut port = bind(&vault, &relative("work/sub/note.md"));

    fs::rename(vault.join("work/sub"), vault.join("work/renamed")).expect("rename bound parent");
    let decoy = fixture.dir("vault/work/sub");

    let attempt = CommitAttempt::execute(request("attempt-rename", HELLO), &mut port, || false);

    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Committed(_))
    ));
    assert_eq!(
        fs::read(vault.join("work/renamed/note.md")).expect("read original bound parent"),
        HELLO
    );
    assert!(entry_names(&decoy).is_empty());
}

#[test]
fn symlink_replaced_ancestor_does_not_redirect_commit() {
    let fixture = Fixture::new("symlink-ancestor");
    let vault = fixture.dir("vault");
    fixture.dir("vault/work/sub");
    let decoy = fixture.dir("decoy");
    fixture.dir("decoy/sub");
    let mut port = bind(&vault, &relative("work/sub/note.md"));

    fs::rename(vault.join("work"), vault.join("work-old")).expect("move original ancestor");
    symlink(&decoy, vault.join("work")).expect("replace ancestor with symlink");

    let attempt = CommitAttempt::execute(
        request("attempt-symlink-ancestor", HELLO),
        &mut port,
        || false,
    );

    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::Committed(_))
    ));
    assert_eq!(
        fs::read(vault.join("work-old/sub/note.md")).expect("read original ancestor target"),
        HELLO
    );
    assert!(entry_names(&decoy.join("sub")).is_empty());
    assert!(
        fs::symlink_metadata(vault.join("work"))
            .expect("replacement metadata")
            .file_type()
            .is_symlink()
    );
}

#[test]
fn cancelled_attempt_discards_only_its_anonymous_stage() {
    let fixture = Fixture::new("cancel-nested");
    let vault = fixture.dir("vault");
    let parent = fixture.dir("vault/work");
    let sibling = parent.join("sibling.txt");
    fs::write(&sibling, b"sibling\n").expect("write sibling");
    let mut port = bind(&vault, &relative("work/note.md"));

    let mut boundaries = 0u32;
    let attempt = CommitAttempt::execute(request("attempt-cancel", HELLO), &mut port, || {
        boundaries += 1;
        boundaries > 1
    });

    assert_eq!(boundaries, 2);
    assert!(matches!(
        attempt.outcome(),
        Some(CommitOutcome::NotPublished(RefusalReason::Cancelled))
    ));
    assert_eq!(fs::read(&sibling).expect("read sibling"), b"sibling\n");
    assert_eq!(entry_names(&parent), vec!["sibling.txt"]);
}

#[test]
fn two_independent_bindings_contending_for_same_name_do_not_overwrite() {
    let fixture = Fixture::new("contending-bindings");
    let vault = fixture.dir("vault");
    let parent = fixture.dir("vault/work");
    let target = relative("work/note.md");
    let mut first = bind(&vault, &target);
    let mut second = bind(&vault, &target);

    let first_thread = std::thread::spawn(move || {
        CommitAttempt::execute(
            request("attempt-first", b"first bytes\n"),
            &mut first,
            || false,
        )
    });
    let second_thread = std::thread::spawn(move || {
        CommitAttempt::execute(
            request("attempt-second", b"second bytes\n"),
            &mut second,
            || false,
        )
    });
    let first_attempt = first_thread.join().expect("join first attempt");
    let second_attempt = second_thread.join().expect("join second attempt");

    let committed = [&first_attempt, &second_attempt]
        .iter()
        .filter(|attempt| matches!(attempt.outcome(), Some(CommitOutcome::Committed(_))))
        .count();
    let refused = [&first_attempt, &second_attempt]
        .iter()
        .filter(|attempt| {
            matches!(
                attempt.outcome(),
                Some(CommitOutcome::NotPublished(RefusalReason::AlreadyExists))
            )
        })
        .count();
    assert_eq!(committed, 1);
    assert_eq!(refused, 1);

    let contested = fs::read(parent.join("note.md")).expect("read contested target");
    assert!(contested == b"first bytes\n" || contested == b"second bytes\n");
    assert_eq!(entry_names(&parent), vec!["note.md"]);
}
