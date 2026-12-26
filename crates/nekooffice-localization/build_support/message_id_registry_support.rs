//! Line parsing, naming and ordering helpers for `message_id_registry`.

use super::RegistryError::*;
use super::{
    BASE_A, BASE_B, BASE_EACH, BASE_TOTAL, Entry, MAX_LINE_BYTES, RegistryError, SliceFile,
    SliceKind,
};
use std::ffi::OsStr;

pub(crate) fn io_error(file: &str, error: impl ToString) -> RegistryError {
    Io {
        file: file.to_owned(),
        detail: error.to_string(),
    }
}

pub(crate) fn limit_error(
    file: Option<&str>,
    line: Option<usize>,
    limit: usize,
    actual: usize,
) -> RegistryError {
    LimitExceeded {
        file: file.map(str::to_owned),
        line,
        limit,
        actual,
    }
}

pub(crate) fn check_base_counts(a_count: usize, b_count: usize) -> Result<(), RegistryError> {
    let total = a_count.saturating_add(b_count);
    if total != BASE_TOTAL {
        return Err(TotalBaseCount {
            expected: BASE_TOTAL,
            actual: total,
        });
    }
    if a_count != BASE_EACH {
        return Err(BaseCount {
            file: BASE_A.to_owned(),
            expected: BASE_EACH,
            actual: a_count,
        });
    }
    if b_count != BASE_EACH {
        return Err(BaseCount {
            file: BASE_B.to_owned(),
            expected: BASE_EACH,
            actual: b_count,
        });
    }
    Ok(())
}

pub(crate) fn raw_count(text: &str) -> usize {
    text.split('\n')
        .filter(|raw| {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let trimmed = line.trim_matches(|character: char| character.is_ascii_whitespace());
            !trimmed.is_empty() && !trimmed.starts_with('#')
        })
        .count()
}

pub(crate) fn parse_lines(file: &SliceFile) -> Result<Vec<Entry>, RegistryError> {
    let mut entries = Vec::new();
    for (index, raw) in file.text.split('\n').enumerate() {
        let line_no = index + 1;
        // Check the raw line (after stripping CR) before skipping comments/blank lines.
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.len() > MAX_LINE_BYTES {
            return Err(limit_error(
                Some(&file.name),
                Some(line_no),
                MAX_LINE_BYTES,
                line.len(),
            ));
        }
        let trimmed = line.trim_matches(|character: char| character.is_ascii_whitespace());
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        entries.push((line_no, trimmed.to_owned()));
    }
    Ok(entries)
}

pub(crate) fn parse_slice_name(name: &str) -> Result<SliceKind, RegistryError> {
    if name == BASE_A {
        return Ok(SliceKind::BaseA);
    }
    if name == BASE_B {
        return Ok(SliceKind::BaseB);
    }
    let invalid = |reason| InvalidFileName {
        name: name.to_owned(),
        reason,
    };
    if name.starts_with("00_") {
        return Err(invalid("reserved base prefix"));
    }
    let stem = name
        .strip_suffix(".ids")
        .ok_or_else(|| invalid("must end with .ids"))?;
    let (prefix, rest) = stem
        .split_once('_')
        .ok_or_else(|| invalid("missing numeric prefix and separator"))?;
    if prefix.is_empty() || prefix.starts_with('0') || !prefix.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid(
            "numeric prefix must be positive without leading zero",
        ));
    }
    let Ok(prefix) = prefix.parse::<u32>() else {
        return Err(invalid("numeric prefix exceeds u32"));
    };
    let mut bytes = rest.bytes();
    let Some(first) = bytes.next() else {
        return Err(invalid("missing slice name"));
    };
    if !first.is_ascii_lowercase()
        || !bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(invalid("slice name must be lowercase ident"));
    }
    Ok(SliceKind::Slice(prefix))
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EntryOrder {
    Valid(SliceKind, String),
    InvalidName(String),
    NonUtf8(Vec<u8>),
}

// Sort valid names by SliceKind then file name; malformed names follow in a
// stable order so directory iteration never decides which error is returned.
pub(crate) fn entry_order(name: &OsStr) -> EntryOrder {
    match name.to_str() {
        Some(text) => match parse_slice_name(text) {
            Ok(kind) => EntryOrder::Valid(kind, text.to_owned()),
            Err(_) => EntryOrder::InvalidName(text.to_owned()),
        },
        None => EntryOrder::NonUtf8(name.as_encoded_bytes().to_vec()),
    }
}

pub(crate) fn is_rust_keyword(token: &str) -> bool {
    matches!(
        token,
        "Self"
            | "as"
            | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
            | "try"
            | "union"
    )
}
