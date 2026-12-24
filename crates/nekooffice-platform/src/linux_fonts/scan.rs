//! Bounded directory walk and per-file fontdb loading. Host fonts are never
//! discovered implicitly; paths are internal and never leave the adapter.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use fontdb::{Database, FaceInfo, Source, Stretch, Style};
use nekooffice_fonts::{
    CancelFlag, CatalogFailure, Coverage, FontFamily, FontFamilyName, FontVariant, LIMITS,
    Monospace,
};

use super::config::ScanError;

struct DirScan {
    db: Database,
    entries: usize,
    bytes: u64,
    faces: usize,
    skipped_files: usize,
}

pub(super) fn scan_dirs(
    dirs: &[PathBuf],
    cancel: &CancelFlag,
) -> Result<(Database, nekooffice_fonts::Catalog, usize), ScanError> {
    let mut state = DirScan {
        db: Database::new(),
        entries: 0,
        bytes: 0,
        faces: 0,
        skipped_files: 0,
    };
    let mut visited_dirs = BTreeSet::new();
    for dir in dirs {
        if cancel.is_cancelled() {
            return Err(ScanError::Cancelled);
        }
        let key = std::fs::canonicalize(dir)
            .map_err(|_| ScanError::Catalog(CatalogFailure::DirectoryUnreadable))?;
        if visited_dirs.insert(key) {
            walk_dir(dir, 0, &mut state, &mut visited_dirs, cancel)?;
        }
    }
    let catalog = system_catalog(&state.db);
    // Empty or fully malformed catalogs are still successful results.
    Ok((state.db.clone(), catalog, state.skipped_files))
}

fn system_catalog(db: &Database) -> nekooffice_fonts::Catalog {
    let mut families: BTreeMap<String, FontFamily> = BTreeMap::new();
    let mut variable_cache: BTreeMap<PathBuf, Vec<bool>> = BTreeMap::new();
    for face in db.faces() {
        let variable = variable_face(face, &mut variable_cache);
        let variant = variant(face, variable);
        let monospace = if face.monospaced {
            Monospace::Monospaced
        } else {
            Monospace::Proportional
        };
        for (name, _) in &face.families {
            let Ok(name) = FontFamilyName::parse(name) else {
                continue;
            };
            let key = name.as_str().to_owned();
            let entry = families.entry(key).or_insert_with(|| FontFamily {
                name,
                variants: Vec::new(),
                monospace,
                coverage: Coverage::Unverified,
            });
            if !entry.variants.contains(&variant) {
                entry.variants.push(variant);
            }
            if entry.monospace != monospace {
                entry.monospace = Monospace::Unknown;
            }
        }
    }
    nekooffice_fonts::Catalog::from_system(families.into_values())
}

fn variable_face(face: &FaceInfo, cache: &mut BTreeMap<PathBuf, Vec<bool>>) -> bool {
    let path = match &face.source {
        Source::File(path) | Source::SharedFile(path, _) => path,
        Source::Binary(_) => return false,
    };
    let flags = cache.entry(path.clone()).or_insert_with(|| {
        std::fs::read(path)
            .map(|data| {
                (0..ttf_face_count(&data))
                    .map(|index| has_fvar(&data, index))
                    .collect()
            })
            .unwrap_or_default()
    });
    flags.get(face.index as usize).copied().unwrap_or(false)
}

fn ttf_face_count(data: &[u8]) -> usize {
    if data.get(0..4) == Some(b"ttcf") {
        let count = data
            .get(8..12)
            .map(|bytes| u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
            .unwrap_or(0);
        (count as usize).min(LIMITS.max_faces)
    } else {
        1
    }
}

fn has_fvar(data: &[u8], index: usize) -> bool {
    let offset = if data.get(0..4) == Some(b"ttcf") {
        let at = 12usize.saturating_add(index.saturating_mul(4));
        let Some(bytes) = data.get(at..at + 4) else {
            return false;
        };
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize
    } else if index == 0 {
        0
    } else {
        return false;
    };
    let Some(header) = data.get(offset..offset.saturating_add(12)) else {
        return false;
    };
    let tables = u16::from_be_bytes([header[4], header[5]]) as usize;
    for table in 0..tables {
        let record = offset
            .saturating_add(12)
            .saturating_add(table.saturating_mul(16));
        let Some(tag) = data.get(record..record.saturating_add(4)) else {
            return false;
        };
        if tag == b"fvar" {
            return true;
        }
    }
    false
}

fn variant(face: &FaceInfo, variable: bool) -> FontVariant {
    FontVariant {
        weight: face.weight.0,
        italic: matches!(face.style, Style::Italic),
        oblique: matches!(face.style, Style::Oblique),
        stretch: match face.stretch {
            Stretch::UltraCondensed => 1,
            Stretch::ExtraCondensed => 2,
            Stretch::Condensed => 3,
            Stretch::SemiCondensed => 4,
            Stretch::Normal => 5,
            Stretch::SemiExpanded => 6,
            Stretch::Expanded => 7,
            Stretch::ExtraExpanded => 8,
            Stretch::UltraExpanded => 9,
        },
        variable,
    }
}

fn walk_dir(
    root: &Path,
    depth: usize,
    state: &mut DirScan,
    visited_dirs: &mut BTreeSet<PathBuf>,
    cancel: &CancelFlag,
) -> Result<(), ScanError> {
    if cancel.is_cancelled() {
        return Err(ScanError::Cancelled);
    }
    if depth > LIMITS.max_scan_depth {
        return Err(ScanError::Catalog(CatalogFailure::LimitExceeded));
    }
    let read_dir = std::fs::read_dir(root)
        .map_err(|_| ScanError::Catalog(CatalogFailure::DirectoryUnreadable))?;
    let mut entries: Vec<_> = read_dir
        .map(|entry| entry.map_err(|_| ScanError::Catalog(CatalogFailure::DirectoryUnreadable)))
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        if cancel.is_cancelled() {
            return Err(ScanError::Cancelled);
        }
        state.entries += 1;
        if state.entries > LIMITS.max_scan_entries {
            return Err(ScanError::Catalog(CatalogFailure::LimitExceeded));
        }
        let path = entry.path();
        let meta = match std::fs::metadata(&path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err(ScanError::Catalog(CatalogFailure::DirectoryUnreadable));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => continue,
            Err(_) => return Err(ScanError::Catalog(CatalogFailure::DirectoryUnreadable)),
        };
        if meta.is_dir() {
            if depth >= LIMITS.max_scan_depth {
                return Err(ScanError::Catalog(CatalogFailure::LimitExceeded));
            }
            let key = std::fs::canonicalize(&path)
                .map_err(|_| ScanError::Catalog(CatalogFailure::DirectoryUnreadable))?;
            if visited_dirs.insert(key) {
                walk_dir(&path, depth + 1, state, visited_dirs, cancel)?;
            }
            continue;
        }
        if !meta.is_file() || !is_font_file(&path) {
            continue;
        }
        if meta.len() > LIMITS.max_font_bytes {
            return Err(ScanError::Catalog(CatalogFailure::LimitExceeded));
        }
        state.bytes = state.bytes.saturating_add(meta.len());
        if state.bytes > LIMITS.max_total_bytes {
            return Err(ScanError::Catalog(CatalogFailure::LimitExceeded));
        }
        let before = state.db.faces().count();
        match state.db.load_font_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                return Err(ScanError::Catalog(CatalogFailure::DirectoryUnreadable));
            }
            Err(_) => continue,
        }
        let after = state.db.faces().count();
        if after == before {
            state.skipped_files += 1;
            continue;
        }
        state.faces += after.saturating_sub(before);
        if state.faces > LIMITS.max_faces {
            return Err(ScanError::Catalog(CatalogFailure::LimitExceeded));
        }
    }
    Ok(())
}

fn is_font_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .as_deref(),
        Some("ttf" | "otf" | "ttc" | "otc")
    )
}
