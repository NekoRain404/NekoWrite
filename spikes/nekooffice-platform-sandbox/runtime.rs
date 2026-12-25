//! Host runtime-file discovery for the fixed fixture.
//!
//! Only the dynamic loader and libc-family files reported by `ldd` are mounted
//! read-only, one file at a time. The spike never binds a whole library
//! directory: `/usr/lib` on the development host is tens of gigabytes and
//! would expose thousands of unrelated executables.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeFile {
    pub host: PathBuf,
    pub guest: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeFiles {
    files: Vec<RuntimeFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError(String);

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RuntimeError {}

fn allowed_basename(name: &str) -> bool {
    name == "libc.so.6"
        || name == "libgcc_s.so.1"
        || name == "libm.so.6"
        || (name.starts_with("ld-linux-") && name.contains(".so."))
}

fn checked_runtime_path(path: &Path) -> Result<PathBuf, RuntimeError> {
    if !path.is_absolute() {
        return Err(RuntimeError(format!(
            "runtime path must be absolute: {}",
            path.display()
        )));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(RuntimeError(format!(
            "runtime path must not contain ..: {}",
            path.display()
        )));
    }
    let mut prefix = PathBuf::new();
    for component in path.components() {
        prefix.push(component.as_os_str());
        let metadata = fs::symlink_metadata(&prefix).map_err(|error| {
            RuntimeError(format!("runtime ancestor {}: {error}", prefix.display()))
        })?;
        if metadata.file_type().is_symlink() {
            let alias = matches!(prefix.to_str(), Some("/lib" | "/lib64" | "/usr/lib64"));
            if !alias {
                return Err(RuntimeError(format!(
                    "runtime path must not contain symlink ancestor: {}",
                    prefix.display()
                )));
            }
        }
    }
    fs::canonicalize(path)
        .map_err(|error| RuntimeError(format!("canonicalize runtime {}: {error}", path.display())))
}

fn allowed_runtime_prefix(path: &Path) -> bool {
    ["/usr/lib", "/usr/lib64", "/lib", "/lib64"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

pub(crate) fn validate_runtime_target(target: &Path) -> Result<RuntimeFile, RuntimeError> {
    let host = checked_runtime_path(target)?;
    let Some(name) = host.file_name().and_then(|name| name.to_str()) else {
        return Err(RuntimeError(format!(
            "non-UTF-8 runtime target: {}",
            target.display()
        )));
    };
    if !allowed_basename(name) || !allowed_runtime_prefix(&host) {
        return Err(RuntimeError(format!(
            "disallowed runtime dependency {name:?} at {}",
            host.display()
        )));
    }
    let metadata = fs::symlink_metadata(&host)
        .map_err(|error| RuntimeError(format!("runtime metadata {}: {error}", host.display())))?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(RuntimeError(format!(
            "runtime dependency is not a regular non-symlink file: {}",
            host.display()
        )));
    }
    let guest = if name.starts_with("ld-linux-") {
        PathBuf::from("/lib64").join(name)
    } else {
        host.clone()
    };
    Ok(RuntimeFile { host, guest })
}

impl RuntimeFiles {
    pub fn discover(ldd: &Path, fixture: &Path) -> Result<Self, RuntimeError> {
        let metadata = fs::symlink_metadata(ldd)
            .map_err(|error| RuntimeError(format!("ldd metadata {}: {error}", ldd.display())))?;
        if !metadata.file_type().is_file() {
            return Err(RuntimeError(format!(
                "ldd is not a regular file: {}",
                ldd.display()
            )));
        }
        let output = Command::new(ldd)
            .arg(fixture)
            .output()
            .map_err(|error| RuntimeError(format!("run ldd: {error}")))?;
        if !output.status.success() {
            return Err(RuntimeError(format!(
                "ldd failed: status={} stderr={}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        let stdout = String::from_utf8(output.stdout)
            .map_err(|_| RuntimeError("ldd output is not UTF-8".into()))?;
        let mut resolved = Vec::new();
        for line in stdout.lines() {
            let line = line.trim();
            if line.is_empty()
                || line == "linux-vdso.so.1"
                || line.starts_with("linux-vdso.so.1 ")
                || line.contains("not a dynamic executable")
            {
                continue;
            }
            let Some((_, right)) = line.split_once("=>") else {
                return Err(RuntimeError(format!("unrecognized ldd line: {line}")));
            };
            let Some(target) = right.split_whitespace().next() else {
                return Err(RuntimeError(format!("missing ldd target: {line}")));
            };
            if target == "not" || target.starts_with('(') {
                return Err(RuntimeError(format!("unresolved ldd dependency: {line}")));
            }
            let host = PathBuf::from(target);
            let file = validate_runtime_target(&host)
                .map_err(|error| RuntimeError(format!("{error} in {line}")))?;
            resolved.push(file);
        }
        let has_libc = resolved.iter().any(|file| {
            file.guest
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name == "libc.so.6")
        });
        let has_loader = resolved
            .iter()
            .any(|file| file.guest.to_string_lossy().starts_with("/lib64/ld-linux-"));
        if !has_libc || !has_loader {
            return Err(RuntimeError(
                "ldd did not report libc.so.6 and an ld-linux loader".into(),
            ));
        }
        let mut seen = BTreeSet::new();
        resolved.retain(|file| seen.insert(file.guest.clone()));
        resolved.sort_by(|left, right| left.guest.cmp(&right.guest));
        Ok(Self { files: resolved })
    }

    pub fn files(&self) -> &[RuntimeFile] {
        &self.files
    }

    pub fn guest_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = BTreeSet::new();
        for file in &self.files {
            let mut parent = file.guest.parent();
            while let Some(path) = parent {
                if path.as_os_str().is_empty() || path == Path::new("/") {
                    break;
                }
                dirs.insert(path.to_path_buf());
                parent = path.parent();
            }
        }
        dirs.into_iter().collect()
    }

    pub fn guest_basenames(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .files
            .iter()
            .filter_map(|file| {
                file.guest
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(str::to_owned)
            })
            .collect();
        names.sort();
        names
    }

    pub fn from_files_for_test(files: Vec<RuntimeFile>) -> Self {
        Self { files }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_is_exact_and_rejects_other_libraries() {
        assert!(allowed_basename("libc.so.6"));
        assert!(allowed_basename("libgcc_s.so.1"));
        assert!(allowed_basename("libm.so.6"));
        assert!(allowed_basename("ld-linux-x86-64.so.2"));
        assert!(!allowed_basename("libcap.so.2"));
        assert!(!allowed_basename("libz.so.1"));
        assert!(!allowed_basename("ld-linux.so"));
    }

    #[test]
    fn runtime_target_rejects_fake_loader_and_symlink_ancestors() {
        assert!(validate_runtime_target(Path::new("/tmp/ld-linux-x86-64.so.2")).is_err());
        let base = std::env::current_exe()
            .expect("current exe")
            .parent()
            .expect("test dir")
            .join(format!("nko120-runtime-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let fake = base.join("fake");
        fs::create_dir_all(&fake).expect("fake dir");
        let fake_loader = fake.join("ld-linux-x86-64.so.2");
        fs::write(&fake_loader, b"fake").expect("fake loader");
        assert!(validate_runtime_target(&fake_loader).is_err());
        let real = base.join("real");
        fs::create_dir_all(&real).expect("real dir");
        let real_lib = real.join("libc.so.6");
        fs::write(&real_lib, b"fake libc").expect("real lib");
        let link_dir = base.join("link");
        std::os::unix::fs::symlink(&real, &link_dir).expect("symlink dir");
        let error = validate_runtime_target(&link_dir.join("libc.so.6"))
            .expect_err("symlink ancestor must be rejected");
        assert!(error.to_string().contains("symlink"), "{error}");
        let link_file = base.join("libc-link.so.6");
        std::os::unix::fs::symlink(&real_lib, &link_file).expect("symlink file");
        assert!(validate_runtime_target(&link_file).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn guest_parent_directories_are_ordered_and_deduplicated() {
        let files = RuntimeFiles::from_files_for_test(vec![
            RuntimeFile {
                host: "/usr/lib/libc.so.6".into(),
                guest: "/usr/lib/libc.so.6".into(),
            },
            RuntimeFile {
                host: "/usr/lib/libgcc_s.so.1".into(),
                guest: "/usr/lib/libgcc_s.so.1".into(),
            },
            RuntimeFile {
                host: "/usr/lib64/ld-linux-x86-64.so.2".into(),
                guest: "/lib64/ld-linux-x86-64.so.2".into(),
            },
        ]);
        assert_eq!(
            files.guest_dirs(),
            vec![
                PathBuf::from("/lib64"),
                PathBuf::from("/usr"),
                PathBuf::from("/usr/lib")
            ]
        );
        assert_eq!(
            files.guest_basenames(),
            vec![
                "ld-linux-x86-64.so.2".to_owned(),
                "libc.so.6".to_owned(),
                "libgcc_s.so.1".to_owned()
            ]
        );
    }
}
