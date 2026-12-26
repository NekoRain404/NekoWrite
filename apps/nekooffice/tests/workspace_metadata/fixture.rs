use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::validation::validate_metadata;

pub const SPECIAL_WORKSPACE_REL: &str = "workspace 中文 \"quote\" \\backslash";
pub const LAYOUT_APP_REL: &str = "apps/nekooffice";
pub const LAYOUT_DOCS_REL: &str = "crates/nekooffice-docs";
pub const LAYOUT_ENGINE_PACK_REL: &str = "crates/nekooffice-engine-pack";
pub const LAYOUT_NOTE_REL: &str = "crates/nekooffice-note";
pub const LAYOUT_TEX_REL: &str = "crates/nekooffice-tex";
pub const LAYOUT_STORAGE_REL: &str = "crates/nekooffice-storage";
pub const LAYOUT_PLATFORM_REL: &str = "crates/nekooffice-platform";
pub const LAYOUT_MIGRATION_REL: &str = "crates/nekooffice-migration";
pub const LAYOUT_LOCALIZATION_REL: &str = "crates/nekooffice-localization";
pub const LAYOUT_APPEARANCE_REL: &str = "crates/nekooffice-appearance";
pub const LAYOUT_FONTS_REL: &str = "crates/nekooffice-fonts";
pub const LAYOUT_WRITER_REL: &str = "crates/nekooffice-writer";
pub const LAYOUT_TAURI_REL: &str = "apps/desktop/src-tauri";
pub const LAYOUT_RATEX_REL: &str = "spikes/nekooffice-ratex";
pub const LAYOUT_SHELL_REL: &str = "spikes/nekooffice-nsh-shell";
pub const LAYOUT_ADAPTER_REL: &str = "spikes/nekooffice-nsh-shell/adapter-ratex";
pub const LAYOUT_PORT_REL: &str = "spikes/nekooffice-nsh-shell/adapter-ratex/ratex-gtk4-port";
pub const LAYOUT_REFERENCE_REL: &str = "references/nekooffice/reference-package";

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("apps")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn target_tmpdir() -> Result<PathBuf, String> {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(&path)
        .map_err(|error| format!("create CARGO_TARGET_TMPDIR {path:?}: {error}"))?;
    fs::canonicalize(&path)
        .map_err(|error| format!("canonicalize CARGO_TARGET_TMPDIR {path:?}: {error}"))
}

pub struct Fixture {
    base: PathBuf,
    target: PathBuf,
    finished: bool,
}

impl Fixture {
    pub fn new(label: &str) -> Result<Self, String> {
        let tmp = target_tmpdir()?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| format!("clock error: {error}"))?
            .as_nanos();
        let mut base = None;
        for attempt in 0..100 {
            let candidate = tmp.join(format!(
                "nko-100-{label}-{}-{nanos}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&candidate) {
                Ok(()) => {
                    base = Some(candidate);
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!("create fixture directory {candidate:?}: {error}"));
                }
            }
        }
        let base = base.ok_or("could not create exclusive fixture directory")?;
        let fixture = Self {
            target: base.join("target"),
            base,
            finished: false,
        };
        fs::create_dir(&fixture.target)
            .map_err(|error| format!("create fixture target {:?}: {error}", fixture.target))?;
        Ok(fixture)
    }

    pub fn base(&self) -> &Path {
        &self.base
    }

    pub fn target(&self) -> &Path {
        &self.target
    }

    pub fn path(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.base.join(relative)
    }

    pub fn create_dir(&self, relative: impl AsRef<Path>) -> Result<PathBuf, String> {
        let path = self.path(relative);
        fs::create_dir_all(&path)
            .map_err(|error| format!("create fixture directory {path:?}: {error}"))?;
        Ok(path)
    }

    pub fn write_new_file(
        &self,
        relative: impl AsRef<Path>,
        contents: &str,
    ) -> Result<PathBuf, String> {
        let path = self.path(relative);
        let parent = path
            .parent()
            .ok_or_else(|| format!("fixture file has no parent: {path:?}"))?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("create fixture directory {parent:?}: {error}"))?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| format!("create_new {path:?}: {error}"))?;
        file.write_all(contents.as_bytes())
            .map_err(|error| format!("write {path:?}: {error}"))?;
        Ok(path)
    }

    fn write_package(
        &self,
        package_rel: &Path,
        name: &str,
        edition: &str,
        extra_manifest: &str,
        lock_packages: Option<&[(&str, &[&str])]>,
    ) -> Result<(), String> {
        let manifest = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"{edition}\"\npublish = false\n{extra_manifest}"
        );
        self.write_new_file(package_rel.join("Cargo.toml"), &manifest)?;
        self.write_new_file(
            package_rel.join("src/lib.rs"),
            "pub fn fixture() -> bool { true }\n",
        )?;
        if let Some(packages) = lock_packages {
            self.write_new_file(package_rel.join("Cargo.lock"), &minimal_lock(packages))?;
        }
        Ok(())
    }

    pub fn create_special_character_workspace(&self) -> Result<(PathBuf, PathBuf), String> {
        let workspace_rel = Path::new(SPECIAL_WORKSPACE_REL);
        let extra_manifest = "\n[workspace]\n";
        self.write_package(
            workspace_rel,
            "nko100_fixture",
            "2024",
            extra_manifest,
            Some(&[("nko100_fixture", &[])]),
        )?;
        Ok((
            self.path(workspace_rel),
            self.path(workspace_rel.join("Cargo.toml")),
        ))
    }

    /// Build a self-contained copy of the repository layout. Positive layout
    /// fixtures declare an empty `[workspace]` table in excluded standalone
    /// packages so Cargo stops there even when CARGO_TARGET_TMPDIR lives
    /// under the outer repository workspace. Negative controls pass `false`
    /// so the copied root's `exclude` entries remain the only ownership
    /// boundary that can reject a package exposed by removing an exclude.
    pub fn build_workspace_layout(
        &self,
        layout_dir: &str,
        root_manifest: &str,
        declare_standalone_workspaces: bool,
    ) -> Result<PathBuf, String> {
        if root_manifest.trim().is_empty() {
            return Err("root Cargo.toml must not be empty".to_owned());
        }
        let layout_rel = Path::new(layout_dir);
        self.write_new_file(layout_rel.join("Cargo.toml"), root_manifest)?;
        self.write_new_file(
            layout_rel.join("Cargo.lock"),
            &minimal_lock(&[
                ("nko100_fixture_app", &[]),
                ("nko100_fixture_docs", &[]),
                ("nko100_fixture_engine_pack", &[]),
                ("nko100_fixture_note", &[]),
                ("nko100_fixture_tex", &[]),
                ("nko100_fixture_migration", &[]),
                ("nko100_fixture_platform", &[]),
                ("nko100_fixture_storage", &[]),
                ("nko100_fixture_localization", &[]),
                ("nko100_fixture_appearance", &[]),
                ("nko100_fixture_writer", &[]),
            ]),
        )?;

        self.write_package(
            &layout_rel.join(LAYOUT_APP_REL),
            "nko100_fixture_app",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_DOCS_REL),
            "nko100_fixture_docs",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_ENGINE_PACK_REL),
            "nko100_fixture_engine_pack",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_NOTE_REL),
            "nko100_fixture_note",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_TEX_REL),
            "nko100_fixture_tex",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_STORAGE_REL),
            "nko100_fixture_storage",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_PLATFORM_REL),
            "nko100_fixture_platform",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_MIGRATION_REL),
            "nko100_fixture_migration",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_LOCALIZATION_REL),
            "nko100_fixture_localization",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_APPEARANCE_REL),
            "nko100_fixture_appearance",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_FONTS_REL),
            "nko100_fixture_fonts",
            "2024",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_WRITER_REL),
            "nko100_fixture_writer",
            "2024",
            "",
            None,
        )?;
        let standalone_manifest = if declare_standalone_workspaces {
            "\n[workspace]\n"
        } else {
            ""
        };
        self.write_package(
            &layout_rel.join(LAYOUT_TAURI_REL),
            "nko100_fixture_tauri",
            "2021",
            standalone_manifest,
            Some(&[("nko100_fixture_tauri", &[])]),
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_RATEX_REL),
            "nko100_fixture_ratex",
            "2021",
            standalone_manifest,
            Some(&[("nko100_fixture_ratex", &[])]),
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_SHELL_REL),
            "nko100_fixture_shell",
            "2024",
            "\n[workspace]\nexclude = [\"adapter-ratex\"]\n",
            Some(&[("nko100_fixture_shell", &[])]),
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_ADAPTER_REL),
            "nko100_fixture_adapter",
            "2024",
            "\n[workspace]\nmembers = [\".\", \"ratex-gtk4-port\"]\n\n[dependencies]\nnko100_fixture_port = { path = \"ratex-gtk4-port\" }\n",
            Some(&[
                ("nko100_fixture_adapter", &["nko100_fixture_port"]),
                ("nko100_fixture_port", &[]),
            ]),
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_PORT_REL),
            "nko100_fixture_port",
            "2021",
            "",
            None,
        )?;
        self.write_package(
            &layout_rel.join(LAYOUT_REFERENCE_REL),
            "nko100_fixture_reference",
            "2021",
            standalone_manifest,
            Some(&[("nko100_fixture_reference", &[])]),
        )?;

        Ok(self.path(layout_rel))
    }

    // Successful tests consume the fixture and surface cleanup failures; Drop
    // only retries after early errors or panics and must not panic again.
    pub fn finish(mut self) -> Result<(), String> {
        match fs::remove_dir_all(&self.base) {
            Ok(()) => {
                self.finished = true;
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.finished = true;
                Ok(())
            }
            Err(error) => Err(format!("remove fixture directory {:?}: {error}", self.base)),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        if let Err(error) = fs::remove_dir_all(&self.base)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!(
                "fixture cleanup fallback failed for {:?}: {error}",
                self.base
            );
        }
    }
}

fn minimal_lock(packages: &[(&str, &[&str])]) -> String {
    let mut lock = String::from(
        "# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 4\n",
    );
    for (name, dependencies) in packages {
        lock.push_str(&format!(
            "\n[[package]]\nname = \"{name}\"\nversion = \"0.1.0\"\n"
        ));
        if !dependencies.is_empty() {
            lock.push_str("dependencies = [\n");
            for dependency in *dependencies {
                lock.push_str(&format!(" \"{dependency}\",\n"));
            }
            lock.push_str("]\n");
        }
    }
    lock
}

pub const UNRELATED_EXCLUDE_PATH: &str = "nko-100-unrelated-exclude";

// Replacing one quoted literal keeps both inline and multiline exclude arrays
// syntactically valid; deleting an item by text would require owning comma and
// whitespace rules from TOML. The mutated copy still has to pass metadata as
// the same app-and-docs workspace before it can serve as a negative control.
pub fn replace_exclude_entry(root_manifest: &str, entry: &str) -> Result<String, String> {
    let quoted = format!("\"{entry}\"");
    let occurrences = root_manifest.matches(&quoted).count();
    if occurrences != 1 {
        return Err(format!(
            "root Cargo.toml must contain exactly one {quoted} literal, found {occurrences}"
        ));
    }
    let replacement = format!("\"{UNRELATED_EXCLUDE_PATH}\"");
    Ok(root_manifest.replacen(&quoted, &replacement, 1))
}

pub fn metadata_case(
    working_dir: &Path,
    manifest: &Path,
    target_dir: &Path,
    expected_root: &Path,
    expected_members: &[PathBuf],
) -> Result<(), String> {
    let label = manifest.display().to_string();
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args([
            "metadata",
            "--locked",
            "--offline",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(manifest)
        .current_dir(working_dir)
        .env("CARGO_TARGET_DIR", target_dir)
        .output()
        .map_err(|error| format!("spawn cargo metadata for {label}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata for {label} failed with {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("parse metadata for {label}: {error}"))?;
    let expected_root = fs::canonicalize(expected_root)
        .map_err(|error| format!("{label}: canonicalize expected workspace root: {error}"))?;
    let expected_target = fs::canonicalize(target_dir).map_err(|error| {
        format!("{label}: canonicalize expected target {target_dir:?}: {error}")
    })?;
    let expected_manifests = expected_members
        .iter()
        .map(|member| {
            fs::canonicalize(member).map_err(|error| {
                format!("{label}: canonicalize expected member {member:?}: {error}")
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    validate_metadata(
        &metadata,
        &label,
        &expected_root,
        &expected_target,
        &expected_manifests,
    )
}

pub fn with_fixture<T>(
    label: &str,
    body: impl FnOnce(&Fixture) -> Result<T, String>,
) -> Result<T, String> {
    let fixture = Fixture::new(label)?;
    let outcome = body(&fixture);
    match (outcome, fixture.finish()) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(error),
        (Ok(_), Err(error)) => Err(format!("fixture cleanup failed: {error}")),
        (Err(error), Err(cleanup)) => Err(format!("{error}; fixture cleanup failed: {cleanup}")),
    }
}
