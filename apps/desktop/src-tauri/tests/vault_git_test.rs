use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use nekowite_lib::commands::vault_git::{git_operation, GitAction};
use nekowite_lib::state::VaultRegistry;

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn vault() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/vault-git-tests")
        .join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
    fs::create_dir_all(&root).unwrap();
    root
}

#[tokio::test]
async fn git_operation_rejects_unopened_vault() {
    let root = vault();
    let registry = VaultRegistry::default();
    let refused = git_operation(&registry, root.to_str().unwrap(), GitAction::Status).await;
    assert!(refused.unwrap_err().contains("vault root is not open"));
    assert!(!root.join(".git").exists());

    fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn initialized_vault_commits_and_refuses_pull_with_local_changes() {
    let root = vault();
    let registry = VaultRegistry::default();
    let path = root.to_str().unwrap();
    registry.approve_pick(path).unwrap();
    registry.register(path, None).unwrap();
    let result = git_operation(&registry, path, GitAction::Init)
        .await
        .unwrap();
    assert!(result.initialized);
    let local = |key: &str, value: &str| {
        assert!(Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["config", "--local", key, value])
            .status()
            .unwrap()
            .success());
    };
    local("user.name", "NekoWite Test");
    local("user.email", "test@example.invalid");
    fs::write(root.join("note.md"), "initial").unwrap();
    let result = git_operation(
        &registry,
        path,
        GitAction::Commit {
            message: "First note".into(),
        },
    )
    .await
    .unwrap();
    assert!(result.changes.is_empty());
    local("remote.origin.url", "ssh://git.example/notes.git");
    fs::write(root.join("note.md"), "changed").unwrap();
    let refused = git_operation(&registry, path, GitAction::Pull)
        .await
        .unwrap_err();
    assert!(refused.contains("local changes"));
    local("remote.origin.url", "file:///tmp/not-a-network-remote");
    let refused = git_operation(&registry, path, GitAction::Push)
        .await
        .unwrap_err();
    assert!(refused.contains("SSH or HTTPS"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn remote_validation_rejects_credentials_and_local_transports() {
    use nekowite_lib::commands::vault_git::validate_origin;
    assert!(validate_origin("git@code.example:notes/project.git").is_ok());
    assert!(validate_origin("ssh://git@code.example/notes.git").is_ok());
    assert!(validate_origin("https://code.example/notes.git").is_ok());
    for url in [
        "https://user:secret@code.example/notes",
        "file:///tmp/notes",
        "-c core.pager=sh",
        "ssh://host/notes\nexec bad",
        "git@-bad:notes",
        "ssh://-bad/notes",
        "https://-bad/notes",
    ] {
        assert!(validate_origin(url).is_err(), "accepted {url}");
    }
}

/// The app's own bookkeeping stays out of the commit.
///
/// `.nekowite/history/` holds every previous version of every note, the trash
/// holds deleted files, and `.nekowite/index/` changes on almost every edit.
/// Committing them would upload text the user deleted and make the tree dirty
/// after ordinary typing, so all three are excluded at the Git command line.
#[tokio::test]
async fn internal_vault_folders_are_not_committed_or_reported() {
    let root = vault();
    let registry = VaultRegistry::default();
    let path = root.to_str().unwrap();
    registry.approve_pick(path).unwrap();
    registry.register(path, None).unwrap();
    git_operation(&registry, path, GitAction::Init)
        .await
        .unwrap();
    for key_value in [
        ("user.name", "NekoWite Test"),
        ("user.email", "test@example.invalid"),
    ] {
        assert!(Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(["config", "--local", key_value.0, key_value.1])
            .status()
            .unwrap()
            .success());
    }
    fs::create_dir_all(root.join(".nekowite/history")).unwrap();
    fs::create_dir_all(root.join(".nekowite-trash")).unwrap();
    fs::create_dir_all(root.join(".tmp")).unwrap();
    fs::write(
        root.join(".nekowite/history/old.json"),
        "{\"deleted\":true}",
    )
    .unwrap();
    fs::write(root.join(".nekowite-trash/secret.md"), "deleted text").unwrap();
    fs::write(root.join(".tmp/scratch"), "scratch").unwrap();
    fs::write(root.join("note.md"), "kept").unwrap();

    let result = git_operation(
        &registry,
        path,
        GitAction::Commit {
            message: "First note".into(),
        },
    )
    .await
    .unwrap();
    assert!(result.changes.is_empty(), "changes: {}", result.changes);

    let tracked = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["ls-files"])
        .output()
        .unwrap();
    let tracked = String::from_utf8_lossy(&tracked.stdout);
    assert!(tracked.contains("note.md"));
    assert!(
        !tracked.contains(".nekowite"),
        "internal folder was committed: {tracked}"
    );
    assert!(
        !tracked.contains(".tmp"),
        "scratch folder was committed: {tracked}"
    );

    // A change to internal state alone must not make the tree look dirty.
    fs::write(
        root.join(".nekowite/history/old.json"),
        "{\"deleted\":true,\"again\":1}",
    )
    .unwrap();
    fs::write(root.join(".nekowite-trash/secret.md"), "deleted text again").unwrap();
    let result = git_operation(&registry, path, GitAction::Status)
        .await
        .unwrap();
    assert!(
        result.changes.is_empty(),
        "changes after internal write: {}",
        result.changes
    );

    fs::remove_dir_all(root).unwrap();
}
