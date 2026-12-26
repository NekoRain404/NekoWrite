//! Deterministic `MessageId` enum and `ALL` registry generation from `.ids` slices.
//! Build script uses `generate_from_root`; tests include this file via `#[path]`.

use RegistryError::*;
use std::collections::HashMap;
use std::path::Path;

#[path = "message_id_registry_files.rs"]
mod files;
#[path = "message_id_registry_support.rs"]
mod support;
pub use files::load_slices;
use support::{
    check_base_counts, is_rust_keyword, limit_error, parse_lines, parse_slice_name, raw_count,
};

pub const BASE_A: &str = "00_base_a.ids";
pub const BASE_B: &str = "00_base_b.ids";
pub const BASE_EACH: usize = 285;
pub const BASE_TOTAL: usize = 570;
pub const MAX_LINE_BYTES: usize = 256;
pub const MAX_FILE_BYTES: usize = 64 * 1024;
pub const MAX_TOTAL_BYTES: usize = 512 * 1024;
pub const MAX_TOTAL_IDS: usize = 4096;
pub const MAX_TOKEN_PREVIEW_BYTES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliceFile {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    MissingSlicesDir,
    Io {
        file: String,
        detail: String,
    },
    InvalidFileType {
        file: String,
    },
    InvalidFileName {
        name: String,
        reason: &'static str,
    },
    DuplicateSlicePrefix {
        prefix: u32,
        first: String,
        second: String,
    },
    InvalidUtf8 {
        file: String,
    },
    EmptySlice {
        file: String,
    },
    InvalidIdentifier {
        at: Location,
        token: String,
    },
    KeywordIdentifier {
        at: Location,
        token: String,
    },
    DuplicateIdentifier {
        id: String,
        first: Location,
        second: Location,
    },
    MissingBase(&'static str),
    BaseCount {
        file: String,
        expected: usize,
        actual: usize,
    },
    TotalBaseCount {
        expected: usize,
        actual: usize,
    },
    LimitExceeded {
        file: Option<String>,
        line: Option<usize>,
        limit: usize,
        actual: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SliceKind {
    BaseA,
    BaseB,
    Slice(u32),
}

pub(super) type Entry = (usize, String);
pub(super) type Parsed<'a> = (SliceKind, &'a SliceFile, Vec<Entry>);

pub fn is_valid_slice_file_name(name: &str) -> bool {
    parse_slice_name(name).is_ok()
}

pub fn generate(slices: &[SliceFile]) -> Result<String, RegistryError> {
    let mut keyed = Vec::with_capacity(slices.len());
    let mut prefixes: HashMap<u32, String> = HashMap::new();
    let mut base_a_seen = 0usize;
    let mut base_b_seen = 0usize;
    for file in slices {
        let kind = parse_slice_name(&file.name)?;
        match kind {
            SliceKind::BaseA => {
                base_a_seen += 1;
                if base_a_seen > 1 {
                    return Err(InvalidFileName {
                        name: file.name.clone(),
                        reason: "duplicate base filename",
                    });
                }
            }
            SliceKind::BaseB => {
                base_b_seen += 1;
                if base_b_seen > 1 {
                    return Err(InvalidFileName {
                        name: file.name.clone(),
                        reason: "duplicate base filename",
                    });
                }
            }
            SliceKind::Slice(prefix) => {
                if let Some(first) = prefixes.get(&prefix) {
                    return Err(DuplicateSlicePrefix {
                        prefix,
                        first: first.clone(),
                        second: file.name.clone(),
                    });
                }
                prefixes.insert(prefix, file.name.clone());
            }
        }
        keyed.push((kind, file));
    }
    keyed.sort_by_key(|(kind, _)| *kind);
    if base_a_seen == 0 {
        return Err(MissingBase(BASE_A));
    }
    if base_b_seen == 0 {
        return Err(MissingBase(BASE_B));
    }

    let a_count = keyed
        .iter()
        .find(|(kind, _)| *kind == SliceKind::BaseA)
        .map_or(0, |(_, file)| raw_count(&file.text));
    let b_count = keyed
        .iter()
        .find(|(kind, _)| *kind == SliceKind::BaseB)
        .map_or(0, |(_, file)| raw_count(&file.text));
    check_base_counts(a_count, b_count)?;

    let mut parsed: Vec<Parsed<'_>> = Vec::with_capacity(keyed.len());
    let mut total_bytes = 0usize;
    for (kind, file) in keyed {
        if file.text.len() > MAX_FILE_BYTES {
            return Err(limit_error(
                Some(&file.name),
                None,
                MAX_FILE_BYTES,
                file.text.len(),
            ));
        }
        total_bytes = total_bytes
            .checked_add(file.text.len())
            .ok_or_else(|| limit_error(None, None, MAX_TOTAL_BYTES, usize::MAX))?;
        if total_bytes > MAX_TOTAL_BYTES {
            return Err(limit_error(None, None, MAX_TOTAL_BYTES, total_bytes));
        }
        parsed.push((kind, file, parse_lines(file)?));
    }

    let mut all_ids = Vec::new();
    let mut seen: HashMap<String, Location> = HashMap::new();
    for (kind, file, entries) in &parsed {
        if entries.is_empty() && *kind != SliceKind::BaseA && *kind != SliceKind::BaseB {
            return Err(EmptySlice {
                file: file.name.clone(),
            });
        }
        for (line, token) in entries {
            validate_identifier(&file.name, *line, token)?;
            let location = Location {
                file: file.name.clone(),
                line: *line,
            };
            if let Some(first) = seen.get(token) {
                return Err(DuplicateIdentifier {
                    id: token.clone(),
                    first: first.clone(),
                    second: location,
                });
            }
            seen.insert(token.clone(), location);
            all_ids.push(token.clone());
            if all_ids.len() > MAX_TOTAL_IDS {
                return Err(limit_error(None, None, MAX_TOTAL_IDS, all_ids.len()));
            }
        }
    }
    Ok(render(&all_ids))
}

pub fn generate_from_root(root: &Path) -> Result<String, RegistryError> {
    generate(&load_slices(root)?)
}

fn validate_identifier(file: &str, line: usize, token: &str) -> Result<(), RegistryError> {
    let bytes = token.as_bytes();
    let valid = !bytes.is_empty()
        && bytes[0].is_ascii_uppercase()
        && bytes[1..].iter().all(u8::is_ascii_alphanumeric);
    let at = Location {
        file: file.to_owned(),
        line,
    };
    if !valid {
        return Err(InvalidIdentifier {
            at,
            token: preview(token),
        });
    }
    if is_rust_keyword(token) {
        return Err(KeywordIdentifier {
            at,
            token: preview(token),
        });
    }
    Ok(())
}

fn preview(token: &str) -> String {
    let mut out = String::new();
    for character in token.chars() {
        for escaped in character.escape_default() {
            if out.len() + escaped.len_utf8() > MAX_TOKEN_PREVIEW_BYTES {
                return out;
            }
            out.push(escaped);
        }
    }
    out
}

fn render(ids: &[String]) -> String {
    let mut out = String::from(
        "// @generated by build.rs from src/message_id_slices/*.ids; do not edit.\n\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]\n\
         pub enum MessageId {\n",
    );
    for id in ids {
        out.push_str("    ");
        out.push_str(id);
        out.push_str(",\n");
    }
    out.push_str("}\n\nimpl MessageId {\n    pub const ALL: &'static [MessageId] = &[\n");
    for id in ids {
        out.push_str("        Self::");
        out.push_str(id);
        out.push_str(",\n");
    }
    out.push_str("    ];\n}\n");
    out
}
