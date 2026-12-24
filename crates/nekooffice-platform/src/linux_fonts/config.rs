//! Bounded Fontconfig configuration walk. Uses fontconfig-parser path
//! calculation and never calls its unbounded merge_config helper.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use fontconfig_parser::{ConfigPart, parse_config_parts};
use nekooffice_fonts::{CancelFlag, CatalogFailure, LIMITS};

pub(super) enum ConfigSource {
    Environment,
    Fixed(PathBuf),
}

pub(super) fn config_path(source: &ConfigSource) -> Result<PathBuf, CatalogFailure> {
    match source {
        ConfigSource::Fixed(path) => match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => Ok(path.clone()),
            Ok(_) => Err(CatalogFailure::ConfigUnreadable),
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                Err(CatalogFailure::ConfigUnreadable)
            }
            Err(_) => Err(CatalogFailure::ConfigMissing),
        },
        ConfigSource::Environment => environment_config_path(),
    }
}

fn environment_config_path() -> Result<PathBuf, CatalogFailure> {
    if let Some(value) = std::env::var_os("FONTCONFIG_FILE")
        && !value.is_empty()
    {
        let path = PathBuf::from(value);
        return match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => Ok(path),
            Ok(_) => Err(CatalogFailure::ConfigUnreadable),
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                Err(CatalogFailure::ConfigUnreadable)
            }
            Err(_) => Err(CatalogFailure::ConfigMissing),
        };
    }
    let mut candidates = Vec::new();
    if let Some(value) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        candidates.push(PathBuf::from(value).join("fontconfig/fonts.conf"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        candidates.push(PathBuf::from(home).join(".config/fontconfig/fonts.conf"));
    }
    candidates.push(PathBuf::from("/etc/fonts/fonts.conf"));
    for path in candidates {
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_file() => return Ok(path),
            Ok(_) => return Err(CatalogFailure::ConfigUnreadable),
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err(CatalogFailure::ConfigUnreadable);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => continue,
        }
    }
    Err(CatalogFailure::ConfigMissing)
}

pub(super) enum ScanError {
    Cancelled,
    Catalog(CatalogFailure),
}

struct ConfigWalk {
    files: usize,
    bytes: u64,
    visiting: BTreeSet<PathBuf>,
    seen_files: BTreeSet<PathBuf>,
    visiting_dirs: BTreeSet<PathBuf>,
    seen_dirs: BTreeSet<PathBuf>,
    dirs: Vec<PathBuf>,
    dir_keys: BTreeSet<PathBuf>,
}

pub(super) fn collect_dirs(root: &Path, cancel: &CancelFlag) -> Result<Vec<PathBuf>, ScanError> {
    let mut walk = ConfigWalk {
        files: 0,
        bytes: 0,
        visiting: BTreeSet::new(),
        seen_files: BTreeSet::new(),
        visiting_dirs: BTreeSet::new(),
        seen_dirs: BTreeSet::new(),
        dirs: Vec::new(),
        dir_keys: BTreeSet::new(),
    };
    parse_config_file(root, 0, &mut walk, cancel)?;
    Ok(walk.dirs)
}

fn parse_config_file(
    path: &Path,
    depth: usize,
    walk: &mut ConfigWalk,
    cancel: &CancelFlag,
) -> Result<(), ScanError> {
    if cancel.is_cancelled() {
        return Err(ScanError::Cancelled);
    }
    if depth > LIMITS.max_config_depth {
        return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid));
    }
    let canonical = std::fs::canonicalize(path).map_err(map_config_error)?;
    if walk.seen_files.contains(&canonical) {
        return Ok(());
    }
    if walk.visiting.contains(&canonical) {
        return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid));
    }
    if walk.files >= LIMITS.max_config_files {
        return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid));
    }
    let meta = std::fs::metadata(&canonical).map_err(map_config_error)?;
    if !meta.is_file() {
        return Err(ScanError::Catalog(CatalogFailure::ConfigUnreadable));
    }
    let remaining = LIMITS.max_config_bytes.saturating_sub(walk.bytes);
    if meta.len() > remaining || meta.len() > LIMITS.max_config_bytes {
        return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid));
    }
    let mut text = String::new();
    File::open(&canonical)
        .and_then(|file| {
            file.take(remaining + 1)
                .read_to_string(&mut text)
                .map(|_| ())
        })
        .map_err(map_config_error)?;
    if text.len() as u64 > remaining {
        return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid));
    }
    walk.files += 1;
    walk.bytes += text.len() as u64;
    walk.visiting.insert(canonical.clone());
    let parts =
        parse_config_parts(&text).map_err(|_| ScanError::Catalog(CatalogFailure::ConfigInvalid))?;
    for part in parts {
        if cancel.is_cancelled() {
            return Err(ScanError::Cancelled);
        }
        match part {
            ConfigPart::ResetDirs => return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid)),
            ConfigPart::Dir(dir) => {
                let expanded = dir.calculate_path(&canonical);
                register_dir(expanded, walk, cancel)?;
            }
            ConfigPart::Include(include) => {
                let expanded = include.calculate_path(&canonical);
                match std::fs::metadata(&expanded) {
                    Ok(meta) if meta.is_dir() => {
                        parse_config_dir(&expanded, depth + 1, walk, cancel)?
                    }
                    Ok(_) => parse_config_file(&expanded, depth + 1, walk, cancel)?,
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                        ) =>
                    {
                        if !include.ignore_missing {
                            return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid));
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                        return Err(ScanError::Catalog(CatalogFailure::ConfigUnreadable));
                    }
                    Err(_) => {
                        if !include.ignore_missing {
                            return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    walk.visiting.remove(&canonical);
    walk.seen_files.insert(canonical);
    Ok(())
}

fn parse_config_dir(
    path: &Path,
    depth: usize,
    walk: &mut ConfigWalk,
    cancel: &CancelFlag,
) -> Result<(), ScanError> {
    if cancel.is_cancelled() {
        return Err(ScanError::Cancelled);
    }
    if depth > LIMITS.max_config_depth {
        return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid));
    }
    let canonical = std::fs::canonicalize(path).map_err(map_config_error)?;
    if walk.visiting_dirs.contains(&canonical) {
        return Err(ScanError::Catalog(CatalogFailure::ConfigInvalid));
    }
    if walk.seen_dirs.contains(&canonical) {
        return Ok(());
    }
    let meta = std::fs::metadata(&canonical).map_err(map_config_error)?;
    if !meta.is_dir() {
        return Err(ScanError::Catalog(CatalogFailure::ConfigUnreadable));
    }
    let mut paths = Vec::new();
    let entries = std::fs::read_dir(&canonical)
        .map_err(|_| ScanError::Catalog(CatalogFailure::ConfigUnreadable))?;
    for entry in entries {
        let entry = entry.map_err(|_| ScanError::Catalog(CatalogFailure::ConfigUnreadable))?;
        paths.push(entry.path());
    }
    paths.sort();
    walk.visiting_dirs.insert(canonical.clone());
    for entry in paths {
        if cancel.is_cancelled() {
            return Err(ScanError::Cancelled);
        }
        match std::fs::metadata(&entry) {
            Ok(meta) if meta.is_dir() => {
                parse_config_dir(&entry, depth + 1, walk, cancel)?;
            }
            Ok(meta) if meta.is_file() => {
                parse_config_file(&entry, depth, walk, cancel)?;
            }
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err(ScanError::Catalog(CatalogFailure::ConfigUnreadable));
            }
            Err(_) => return Err(ScanError::Catalog(CatalogFailure::ConfigUnreadable)),
        }
    }
    walk.visiting_dirs.remove(&canonical);
    walk.seen_dirs.insert(canonical);
    Ok(())
}

fn map_config_error(error: std::io::Error) -> ScanError {
    match error.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => {
            ScanError::Catalog(CatalogFailure::ConfigMissing)
        }
        std::io::ErrorKind::PermissionDenied => {
            ScanError::Catalog(CatalogFailure::ConfigUnreadable)
        }
        std::io::ErrorKind::InvalidData => ScanError::Catalog(CatalogFailure::ConfigInvalid),
        _ => ScanError::Catalog(CatalogFailure::ConfigUnreadable),
    }
}

fn register_dir(
    path: PathBuf,
    walk: &mut ConfigWalk,
    cancel: &CancelFlag,
) -> Result<(), ScanError> {
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(ScanError::Catalog(CatalogFailure::DirectoryUnreadable)),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(());
        }
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            return Err(ScanError::Catalog(CatalogFailure::DirectoryUnreadable));
        }
        Err(_) => return Err(ScanError::Catalog(CatalogFailure::DirectoryUnreadable)),
    }
    if cancel.is_cancelled() {
        return Err(ScanError::Cancelled);
    }
    // Reading the directory here turns "exists but EACCES" into an explicit
    // refusal before any font face is loaded.
    let readable = std::fs::read_dir(&path)
        .map_err(|_| ScanError::Catalog(CatalogFailure::DirectoryUnreadable))?;
    drop(readable);
    let key = std::fs::canonicalize(&path)
        .map_err(|_| ScanError::Catalog(CatalogFailure::DirectoryUnreadable))?;
    if walk.dir_keys.insert(key) {
        walk.dirs.push(path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn temp(label: &str) -> PathBuf {
        let base = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"));
        let path = base.join(format!(
            "font-config-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }
    fn write(path: &Path, body: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, format!("<fontconfig>{body}</fontconfig>")).unwrap();
    }

    #[test]
    fn duplicate_dirs_and_includes_are_deduplicated_after_path_expansion() {
        let root = temp("dedupe");
        let fonts = root.join("fonts");
        std::fs::create_dir_all(&fonts).unwrap();
        let child = root.join("child.conf");
        write(
            &child,
            &format!(
                "<dir prefix=\"relative\">fonts</dir><dir>{}</dir>",
                fonts.display()
            ),
        );
        let top = root.join("fonts.conf");
        write(
            &top,
            &format!(
                "<dir>{}</dir><include prefix=\"relative\">child.conf</include>",
                fonts.display()
            ),
        );
        let dirs = collect_dirs(&top, &CancelFlag::new()).ok().expect("config");
        assert_eq!(dirs.len(), 1);
        assert_eq!(dirs[0], fonts);
    }

    #[test]
    fn too_many_config_files_and_explicit_permission_failures_are_rejected() {
        let root = temp("files");
        let top = root.join("fonts.conf");
        let mut body = String::new();
        for index in 0..40 {
            let name = format!("part{index}.conf");
            write(&root.join(&name), "");
            body.push_str(&format!("<include prefix=\"relative\">{name}</include>"));
        }
        write(&top, &body);
        assert!(matches!(
            collect_dirs(&top, &CancelFlag::new()),
            Err(ScanError::Catalog(CatalogFailure::ConfigInvalid))
        ));

        let unreadable = root.join("unreadable.conf");
        write(&unreadable, "");
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&unreadable).unwrap().permissions().mode();
        std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
        let readable_as_owner = File::open(&unreadable).is_ok();
        std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(mode)).unwrap();
        if !readable_as_owner {
            let top_unreadable = root.join("top-unreadable.conf");
            write(&top_unreadable, "");
            std::fs::set_permissions(&top_unreadable, std::fs::Permissions::from_mode(0o000))
                .unwrap();
            assert!(matches!(
                collect_dirs(&top_unreadable, &CancelFlag::new()),
                Err(ScanError::Catalog(CatalogFailure::ConfigUnreadable))
            ));
            std::fs::set_permissions(&top_unreadable, std::fs::Permissions::from_mode(mode))
                .unwrap();
        }
    }
}
