//! Linux system-font enumeration over an explicitly configured Fontconfig
//! tree. No host font directory is hard-coded and no source path is exposed.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use fontdb::{Database, Source};
use nekooffice_fonts::{
    CancelFlag, CatalogOutcome, FamilyVerification, FontCatalogPort, FontFamilyName, FontSource,
    SystemCatalog, SystemCatalogRequest,
};

mod config;
mod scan;

use config::{ConfigSource, ScanError, collect_dirs};

pub struct LinuxFontCatalog {
    config: ConfigSource,
    stored: Mutex<Option<Stored>>,
}

struct Stored {
    db: Database,
    paths: BTreeMap<String, Vec<PathBuf>>,
}

impl LinuxFontCatalog {
    pub fn environment() -> Self {
        Self {
            config: ConfigSource::Environment,
            stored: Mutex::new(None),
        }
    }

    pub fn with_config(path: PathBuf) -> Self {
        Self {
            config: ConfigSource::Fixed(path),
            stored: Mutex::new(None),
        }
    }
}

impl FontCatalogPort for LinuxFontCatalog {
    fn scan(&self, _request: &SystemCatalogRequest, cancel: &CancelFlag) -> CatalogOutcome {
        if cancel.is_cancelled() {
            return CatalogOutcome::Cancelled;
        }
        let config = match config::config_path(&self.config) {
            Ok(path) => path,
            Err(failure) => return CatalogOutcome::Failed(failure),
        };
        let dirs = match collect_dirs(&config, cancel) {
            Ok(dirs) => dirs,
            Err(ScanError::Cancelled) => return CatalogOutcome::Cancelled,
            Err(ScanError::Catalog(failure)) => return CatalogOutcome::Failed(failure),
        };
        match scan::scan_dirs(&dirs, cancel) {
            Ok((db, catalog, skipped_files)) => {
                let mut paths: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
                for face in db.faces() {
                    if let Some(path) = source_path(&face.source) {
                        for (family, _) in &face.families {
                            if let Ok(family) = FontFamilyName::parse(family) {
                                let entry = paths.entry(family.into_string()).or_default();
                                if !entry.contains(&path) {
                                    entry.push(path.clone());
                                }
                            }
                        }
                    }
                }
                *self.stored.lock().unwrap_or_else(|e| e.into_inner()) = Some(Stored { db, paths });
                CatalogOutcome::Complete(SystemCatalog {
                    catalog,
                    skipped_files,
                })
            }
            Err(ScanError::Cancelled) => CatalogOutcome::Cancelled,
            Err(ScanError::Catalog(failure)) => CatalogOutcome::Failed(failure),
        }
    }

    fn verify_family(
        &self,
        source: FontSource,
        family: &FontFamilyName,
        cancel: &CancelFlag,
    ) -> FamilyVerification {
        if source != FontSource::System {
            return FamilyVerification::Unavailable;
        }
        let paths = {
            let guard = self.stored.lock().unwrap_or_else(|e| e.into_inner());
            let Some(stored) = guard.as_ref() else {
                return FamilyVerification::Unavailable;
            };
            // Keep the mapping lookup on the scan snapshot; the database is
            // only used as the source of the already-validated path list.
            let _ = &stored.db;
            stored.paths.get(family.as_str()).cloned()
        };
        let Some(paths) = paths else {
            return FamilyVerification::Missing;
        };
        let mut unreadable = false;
        for path in paths {
            if cancel.is_cancelled() {
                return FamilyVerification::Cancelled;
            }
            match std::fs::metadata(&path) {
                Ok(meta) if meta.is_file() => {}
                Ok(_) => continue,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                    unreadable = true;
                    continue;
                }
                Err(_) => {
                    unreadable = true;
                    continue;
                }
            }
            let mut db = Database::new();
            match db.load_font_file(&path) {
                Ok(()) => {
                    if db.faces().any(|face| {
                        !face.families.is_empty()
                            && face.families.iter().any(|(name, _)| {
                                FontFamilyName::parse(name).ok().as_ref() == Some(family)
                            })
                    }) {
                        return FamilyVerification::Verified;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                    unreadable = true;
                }
                Err(_) => {}
            }
        }
        if cancel.is_cancelled() {
            FamilyVerification::Cancelled
        } else if unreadable {
            FamilyVerification::Unavailable
        } else {
            FamilyVerification::Missing
        }
    }
}

fn source_path(source: &Source) -> Option<PathBuf> {
    match source {
        Source::File(path) => Some(path.clone()),
        Source::SharedFile(path, _) => Some(path.clone()),
        Source::Binary(_) => None,
    }
}
