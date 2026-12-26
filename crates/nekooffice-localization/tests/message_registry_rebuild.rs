//! Black-box checks for deterministic generation and Cargo rerun-on-change.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("nko-loc-rebuild-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp root");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn create_fixture(root: &Path) -> PathBuf {
    let crate_dir = root.join("fixture");
    let src = crate_dir.join("src");
    let support = crate_dir.join("build_support");
    let slices = src.join("message_id_slices");
    fs::create_dir_all(&support).expect("support dir");
    fs::create_dir_all(&slices).expect("slices dir");
    fs::write(
        crate_dir.join("Cargo.toml"),
        "[package]\nname = \"nko-loc-rebuild-fixture\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    )
    .expect("manifest");
    fs::write(src.join("lib.rs"), "pub mod message_id;\n").expect("lib");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::copy(source.join("build.rs"), crate_dir.join("build.rs")).expect("build.rs");
    fs::copy(
        source.join("build_support/message_id_registry.rs"),
        support.join("message_id_registry.rs"),
    )
    .expect("registry");
    fs::copy(
        source.join("build_support/message_id_registry_support.rs"),
        support.join("message_id_registry_support.rs"),
    )
    .expect("support");
    fs::copy(
        source.join("build_support/message_id_registry_files.rs"),
        support.join("message_id_registry_files.rs"),
    )
    .expect("files support");
    fs::copy(source.join("src/message_id.rs"), src.join("message_id.rs")).expect("message_id");
    fs::copy(
        source.join("src/message_id_slices/00_base_a.ids"),
        slices.join("00_base_a.ids"),
    )
    .expect("base a");
    fs::copy(
        source.join("src/message_id_slices/00_base_b.ids"),
        slices.join("00_base_b.ids"),
    )
    .expect("base b");
    crate_dir
}

fn find_named(dir: &Path, wanted: &str) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            if let Some(found) = find_named(&path, wanted) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|name| name == wanted) {
            return Some(path);
        }
    }
    None
}

fn run_build(crate_dir: &Path, target_dir: &Path) -> std::process::Output {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    Command::new(cargo)
        .args(["build", "--offline", "--quiet"])
        .current_dir(crate_dir)
        .env("CARGO_TARGET_DIR", target_dir)
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .expect("run cargo")
}

fn build(crate_dir: &Path, target_dir: &Path) -> String {
    let output = run_build(crate_dir, target_dir);
    assert!(
        output.status.success(),
        "cargo build failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let generated = find_named(target_dir, "message_id_generated.rs").expect("generated file");
    fs::read_to_string(generated).expect("generated text")
}

#[test]
fn generation_is_deterministic_and_reruns_on_add_modify_delete() {
    let temp = TempDir::new();
    let crate_dir = create_fixture(&temp.0);
    let target_a = temp.0.join("target-a");
    let target_b = temp.0.join("target-b");

    let first = build(&crate_dir, &target_a);
    let second = build(&crate_dir, &target_b);
    assert_eq!(first, second, "same input must generate identical bytes");

    let slice = crate_dir.join("src/message_id_slices/50_extra.ids");
    fs::write(&slice, "BeforeModify\n").expect("add slice");
    let added = build(&crate_dir, &target_a);
    assert!(added.contains("BeforeModify"));
    assert_ne!(first, added);

    fs::write(&slice, "AfterModify\n").expect("modify slice");
    let modified = build(&crate_dir, &target_a);
    assert!(modified.contains("AfterModify"));
    assert!(!modified.contains("BeforeModify"));
    assert_ne!(added, modified);

    fs::remove_file(&slice).expect("remove slice");
    let removed = build(&crate_dir, &target_a);
    assert!(!removed.contains("AfterModify"));
    assert_eq!(first, removed);
}

#[cfg(unix)]
#[test]
fn invalid_entry_filename_cannot_inject_cargo_rerun_output() {
    let temp = TempDir::new();
    let crate_dir = create_fixture(&temp.0);
    let target = temp.0.join("target-injection");
    let bad_name = "20_bad\ncargo:rerun-if-changed=injected.ids";
    fs::write(
        crate_dir.join("src/message_id_slices").join(bad_name),
        "Injected\n",
    )
    .expect("bad filename");
    let output = run_build(&crate_dir, &target);
    assert!(!output.status.success(), "invalid filename must fail build");
    // Cargo echoes the build script's captured stdout on failure; assert the invalid
    // filename never produced a second cargo directive line.
    let stderr = String::from_utf8_lossy(&output.stderr);
    let directive_lines: Vec<&str> = stderr
        .lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with("cargo:rerun-if-changed="))
        .collect();
    assert!(
        directive_lines.contains(&"cargo:rerun-if-changed=src/message_id_slices"),
        "build script did not emit expected rerun directives: {stderr}"
    );
    assert!(
        !directive_lines.iter().any(|line| line.contains("injected")),
        "injected cargo directive found: {stderr}"
    );
}
