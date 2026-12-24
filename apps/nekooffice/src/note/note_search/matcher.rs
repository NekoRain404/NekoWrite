//! Pure search matching, line positions and bounded sanitized snippets.

use nekooffice_docs::OpenId;

pub const MAX_SEARCH_RESULTS: usize = 100;
pub const MAX_SEARCH_QUERY_SCALARS: usize = 256;
pub const MAX_SNIPPET_SCALARS: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchTab {
    pub open: OpenId,
    pub display: u64,
    pub title: String,
    pub body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchPosition {
    Title,
    Line(usize),
}

impl SearchPosition {
    pub fn label(self) -> String {
        match self {
            Self::Title => "Title".to_owned(),
            Self::Line(line) => format!("Line {line}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub open: OpenId,
    pub display: u64,
    pub title: String,
    pub position: SearchPosition,
    pub snippet: String,
}

impl SearchHit {
    pub fn heading(&self) -> String {
        format!("#{} {}", self.display, self.title)
    }

    pub fn accessible_name(&self) -> String {
        format!(
            "#{} {}; {}; {}",
            self.display,
            self.title,
            self.position.label(),
            self.snippet
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResults {
    pub tabs_open: bool,
    pub total: usize,
    pub hits: Vec<SearchHit>,
}

pub fn normalized_query(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_SEARCH_QUERY_SCALARS).collect())
}

struct LoweredNeedle {
    chars: Vec<char>,
    failure: Vec<usize>,
}

impl LoweredNeedle {
    fn new(query: &str) -> Option<Self> {
        let chars: Vec<char> = query.chars().collect();
        if chars.is_empty() {
            return None;
        }
        let mut failure = vec![0usize; chars.len()];
        let mut matched = 0usize;
        for index in 1..chars.len() {
            while matched > 0 && !scalar_lower_eq(chars[index], chars[matched]) {
                matched = failure[matched - 1];
            }
            if scalar_lower_eq(chars[index], chars[matched]) {
                matched += 1;
            }
            failure[index] = matched;
        }
        Some(Self { chars, failure })
    }
}

struct RawMatch {
    start: usize,
    end: usize,
    start_byte: usize,
    end_byte: usize,
    line: usize,
}

struct ScanResult {
    matches: usize,
    scalars: usize,
    first: Vec<RawMatch>,
}

pub fn search_tabs(tabs: &[SearchTab], raw_query: &str) -> SearchResults {
    let mut results = SearchResults {
        tabs_open: !tabs.is_empty(),
        total: 0,
        hits: Vec::new(),
    };
    let Some(query) = normalized_query(raw_query) else {
        return results;
    };
    let Some(needle) = LoweredNeedle::new(&query) else {
        return results;
    };
    for tab in tabs {
        let title_limit = usize::from(results.hits.len() < MAX_SEARCH_RESULTS);
        let title_scan = scan_text(&tab.title, &needle, title_limit);
        // Title contributes at most its first match per tab.
        if title_scan.matches > 0 {
            results.total += 1;
            if let Some(raw) = title_scan.first.first() {
                results.hits.push(SearchHit {
                    open: tab.open,
                    display: tab.display,
                    title: tab.title.clone(),
                    position: SearchPosition::Title,
                    snippet: snippet(
                        &tab.title,
                        title_scan.scalars,
                        raw.start,
                        raw.end,
                        raw.start_byte,
                        raw.end_byte,
                    ),
                });
            }
        }
        let body_limit = MAX_SEARCH_RESULTS.saturating_sub(results.hits.len());
        let body_scan = scan_text(&tab.body, &needle, body_limit);
        results.total += body_scan.matches;
        for raw in body_scan.first {
            let snippet = snippet(
                &tab.body,
                body_scan.scalars,
                raw.start,
                raw.end,
                raw.start_byte,
                raw.end_byte,
            );
            results.hits.push(SearchHit {
                open: tab.open,
                display: tab.display,
                title: tab.title.clone(),
                position: SearchPosition::Line(raw.line),
                snippet,
            });
        }
    }
    results
}

/// KMP over scalar-aligned lowercase equality. The only per-search heap
/// allocations are the bounded query/needle state and at most 100 matches;
/// the scanned document is streamed once without per-scalar strings.
fn scan_text(text: &str, needle: &LoweredNeedle, limit: usize) -> ScanResult {
    let width = needle.chars.len();
    let mut first = Vec::with_capacity(limit.min(MAX_SEARCH_RESULTS));
    let mut byte_ring = vec![0usize; width];
    let mut newline_ring = vec![false; width];
    let mut ring_pos = 0usize;
    let mut window_newlines = 0usize;
    let mut total_newlines = 0usize;
    let mut scalar_index = 0usize;
    let mut matches = 0usize;
    let mut matched = 0usize;
    for (byte_offset, scalar) in text.char_indices() {
        let index = scalar_index;
        scalar_index += 1;
        let is_newline = scalar == '\n';
        total_newlines += usize::from(is_newline);
        if index >= width {
            window_newlines -= usize::from(newline_ring[ring_pos]);
        }
        byte_ring[ring_pos] = byte_offset;
        newline_ring[ring_pos] = is_newline;
        window_newlines += usize::from(is_newline);
        ring_pos += 1;
        if ring_pos == width {
            ring_pos = 0;
        }

        while matched > 0 && !scalar_lower_eq(scalar, needle.chars[matched]) {
            matched = needle.failure[matched - 1];
        }
        if scalar_lower_eq(scalar, needle.chars[matched]) {
            matched += 1;
        }
        if matched == width {
            matches += 1;
            if first.len() < limit {
                let start = index + 1 - width;
                let end = index + 1;
                // ring_pos is the oldest of the last `width` scalars, which is
                // this match's first scalar.
                let start_byte = byte_ring[ring_pos];
                let line = 1 + total_newlines - window_newlines;
                first.push(RawMatch {
                    start,
                    end,
                    start_byte,
                    end_byte: byte_offset + scalar.len_utf8(),
                    line,
                });
            }
            // Non-overlapping matches: continue after this match's end.
            matched = 0;
        }
    }
    ScanResult {
        matches,
        scalars: scalar_index,
        first,
    }
}

#[inline]
fn scalar_lower_eq(left: char, right: char) -> bool {
    if left.is_ascii() && right.is_ascii() {
        left.eq_ignore_ascii_case(&right)
    } else {
        left.to_lowercase().eq(right.to_lowercase())
    }
}

fn snippet(
    text: &str,
    total: usize,
    start: usize,
    end: usize,
    start_byte: usize,
    end_byte: usize,
) -> String {
    let matched = end - start;
    let mut out = String::new();
    if matched > MAX_SNIPPET_SCALARS - 2 {
        let lead = usize::from(start > 0);
        let take = MAX_SNIPPET_SCALARS - 2 - lead;
        if start > 0 {
            out.push('…');
        }
        out.extend(
            text[start_byte..end_byte]
                .chars()
                .take(take)
                .map(sanitize_scalar),
        );
        out.push('…');
        return out;
    }
    let remaining = MAX_SNIPPET_SCALARS - 2 - matched;
    let before_budget = remaining / 2;
    let after_budget = remaining - before_budget;
    let before = start.min(before_budget);
    let after = (total - end).min(after_budget);
    if start > before {
        out.push('…');
    }
    if before > 0 {
        let mut prefix: Vec<char> = text[..start_byte].chars().rev().take(before).collect();
        prefix.reverse();
        out.extend(prefix.into_iter().map(sanitize_scalar));
    }
    out.extend(
        text[start_byte..end_byte]
            .chars()
            .take(matched)
            .map(sanitize_scalar),
    );
    out.extend(text[end_byte..].chars().take(after).map(sanitize_scalar));
    if end + after < total {
        out.push('…');
    }
    out
}

fn sanitize_scalar(scalar: char) -> char {
    let replace = scalar.is_control()
        || matches!(
            scalar,
            '\u{2028}'
                | '\u{2029}'
                | '\u{061C}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{00AD}'
                | '\u{200B}'..='\u{200D}'
                | '\u{2060}'..='\u{2065}'
                | '\u{FEFF}'
        );
    if replace { ' ' } else { scalar }
}
