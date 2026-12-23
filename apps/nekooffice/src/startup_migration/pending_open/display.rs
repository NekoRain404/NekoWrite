//! Bounded presentation of raw Linux path bytes for pending-open intents.

use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Maximum characters of escaped path text shown for the first pending intent.
pub const MAX_DISPLAY_PATH_CHARS: usize = 120;

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

fn escape_char_token(ch: char) -> String {
    match ch {
        '\\' => "\\\\".to_owned(),
        '\n' => "\\n".to_owned(),
        '\r' => "\\r".to_owned(),
        '\t' => "\\t".to_owned(),
        _ if ch.is_control() || is_bidi_control(ch) => format!("\\u{{{:04X}}}", ch as u32),
        _ => ch.to_string(),
    }
}

/// Escape at most `token_limit` tokens so bounded output never scans or
/// allocates the rest of an oversized argument. Invalid UTF-8 chunks are
/// escaped byte by byte and never merged into valid text.
fn escaped_tokens_up_to(bytes: &[u8], token_limit: usize) -> Vec<String> {
    let mut tokens = Vec::new();
    if token_limit == 0 {
        return tokens;
    }
    'outer: for chunk in bytes.utf8_chunks() {
        for ch in chunk.valid().chars() {
            tokens.push(escape_char_token(ch));
            if tokens.len() == token_limit {
                break 'outer;
            }
        }
        for &byte in chunk.invalid() {
            tokens.push(format!("\\x{byte:02X}"));
            if tokens.len() == token_limit {
                break 'outer;
            }
        }
    }
    tokens
}

/// Presentation text for a path: escapes backslashes, control and bidi
/// controls, and non-UTF-8 bytes, keeps valid text (including CJK) and bounds
/// the result to `max_chars` characters. Truncation keeps whole escaped tokens
/// from the end (filename and extension first) and puts a leading `…` marker;
/// a bounded byte suffix is chunked directly, so a dense invalid tail is still
/// shown as escaped tail bytes.
pub fn bounded_display_path(path: &Path, max_chars: usize) -> String {
    let mut scanned_bytes = 0usize;
    bounded_display_path_impl(path, max_chars, &mut scanned_bytes)
}

/// Counted core: `scanned_bytes` accumulates every input byte handed to the
/// token decoder so tests can assert the bounded window without clocks.
fn bounded_display_path_impl(path: &Path, max_chars: usize, scanned_bytes: &mut usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let bytes = path.as_os_str().as_bytes();
    let token_limit = max_chars.saturating_add(1);
    // Each token consumes at most 4 input bytes, so more than
    // `4 * max_chars` bytes can never fit in `max_chars` characters: only a
    // bounded prefix window is ever decoded.
    let prefix_limit = max_chars.saturating_mul(4);
    if bytes.len() <= prefix_limit {
        *scanned_bytes = (*scanned_bytes).saturating_add(bytes.len());
        let tokens = escaped_tokens_up_to(bytes, token_limit);
        if tokens.len() < token_limit {
            let total_chars: usize = tokens.iter().map(|token| token.chars().count()).sum();
            if total_chars <= max_chars {
                return tokens.concat();
            }
        }
    }
    let budget = max_chars - 1;
    // Each output character consumes at most 4 input bytes; decode only a
    // bounded suffix so an oversized argument is never scanned whole.
    let tail_bytes = budget.saturating_mul(4).saturating_add(16);
    let start = bytes.len().saturating_sub(tail_bytes);
    let suffix = &bytes[start..];
    *scanned_bytes = (*scanned_bytes).saturating_add(suffix.len());
    let suffix_tokens = escaped_tokens_up_to(suffix, suffix.len());
    let mut selected: Vec<&String> = Vec::new();
    let mut used = 0usize;
    for token in suffix_tokens.iter().rev() {
        let length = token.chars().count();
        if used + length > budget {
            break;
        }
        used += length;
        selected.push(token);
    }
    let mut out = String::from("…");
    for token in selected.into_iter().rev() {
        out.push_str(token);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_scan_count_stays_within_prefix_and_tail_windows() {
        let max = MAX_DISPLAY_PATH_CHARS;
        let window_bound = max * 4 + (max - 1) * 4 + 16;

        let ascii = format!("/{}", "a".repeat(8 * 1024 * 1024));
        let mut scanned = 0;
        let display = bounded_display_path_impl(Path::new(&ascii), max, &mut scanned);
        assert_eq!(display.chars().count(), MAX_DISPLAY_PATH_CHARS);
        assert!(display.starts_with('…'));
        assert!(
            scanned <= window_bound,
            "ASCII prefix scan {scanned} exceeds window {window_bound}"
        );

        let cjk = format!("/{}", "文".repeat(1024 * 1024));
        let mut scanned = 0;
        let display = bounded_display_path_impl(Path::new(&cjk), max, &mut scanned);
        assert!(display.chars().count() <= MAX_DISPLAY_PATH_CHARS);
        assert!(display.starts_with('…'));
        assert!(display.ends_with('文'));
        assert!(
            scanned <= window_bound,
            "CJK prefix scan {scanned} exceeds window {window_bound}"
        );

        let short = Path::new("/tmp/笔记.md");
        let mut scanned = 0;
        let display = bounded_display_path_impl(short, max, &mut scanned);
        assert_eq!(display, "/tmp/笔记.md");
        assert_eq!(scanned, "/tmp/笔记.md".len());
    }
}
