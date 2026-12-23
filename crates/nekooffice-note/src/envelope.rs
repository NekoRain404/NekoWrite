//! Source envelope for Markdown/MDX documents (NKO-012, migrated for NKO-101/103).
//!
//! The editable body cannot carry the bytes around Markdown: a UTF-8 BOM, the
//! leading YAML frontmatter block and the document line ending. `Envelope`
//! remembers them from the source so `replace_body` can keep the original
//! prefix byte for byte while the in-memory note replaces only its body.
//!
//! Migrated from `spikes/nekooffice-nsh-shell/examples/workspace/envelope.rs`
//! (NKO-012) without the model serializer `write` path; this slice has no model
//! consumer. No IO and no Markdown/YAML parsing happen here: frontmatter is
//! opaque source bytes. The only text inspection is the delimiter rule and line
//! endings.

const BOM: char = '\u{feff}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::Crlf => "\r\n",
        }
    }
}

/// Opaque prefix (BOM and optional leading frontmatter) plus body accessors for
/// a Markdown/MDX source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    // Keeping one owned source and byte offsets avoids duplicating the body
    // and frontmatter while still returning borrowed slices from `body`.
    source: String,
    bom_bytes: usize,
    front_end: usize,
    eol: LineEnding,
}

impl Envelope {
    /// Capture the envelope of `source` without parsing its YAML or Markdown.
    pub fn read(source: &str) -> Self {
        let bom_bytes = if source.starts_with(BOM) {
            BOM.len_utf8()
        } else {
            0
        };
        let text = &source[bom_bytes..];
        let eol = detect_line_ending(text);
        let front_len = frontmatter_end(text).unwrap_or(0);
        Self {
            source: source.to_owned(),
            bom_bytes,
            front_end: bom_bytes + front_len,
            eol,
        }
    }

    /// Everything after the BOM and any leading frontmatter block.
    pub fn body(&self) -> &str {
        &self.source[self.front_end..]
    }

    /// The exact input, including BOM, raw frontmatter and mixed endings.
    pub fn original(&self) -> &str {
        &self.source
    }

    /// Replace the body as raw source, keeping the original prefix verbatim.
    ///
    /// Unlike a normalized rewrite this never normalizes line endings, never
    /// restores whitespace for an explicitly cleared body, and copies the
    /// original BOM/frontmatter bytes unchanged.
    pub fn replace_body(&self, raw_body: &str) -> String {
        let prefix = &self.source[..self.front_end];
        let mut out = String::with_capacity(prefix.len() + raw_body.len() + 2);
        out.push_str(prefix);
        // Same unterminated-delimiter guard as the original envelope path:
        // add a separator only when this replacement supplies the first
        // non-empty body bytes, otherwise they would glue onto `---`.
        if needs_frontmatter_separator(self.front(), raw_body) {
            out.push_str(self.eol.as_str());
        }
        out.push_str(raw_body);
        out
    }

    fn front(&self) -> &str {
        &self.source[self.bom_bytes..self.front_end]
    }
}

/// True when a non-empty body follows a closing delimiter that ended at EOF
/// without a line break. The replacement must add one document ending or the
/// first body bytes would glue onto `---`.
fn needs_frontmatter_separator(front: &str, body: &str) -> bool {
    !body.is_empty() && !front.is_empty() && !front.ends_with('\n')
}

/// Count CRLF and standalone LF after stripping the BOM. A lone CR is not an
/// ending this editor writes, so it does not vote; ties go to LF.
fn detect_line_ending(text: &str) -> LineEnding {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut crlf = 0usize;
    let mut lf = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'\n' {
            lf += 1;
            index += 1;
        } else if bytes[index] == b'\r' && index + 1 < bytes.len() && bytes[index + 1] == b'\n' {
            crlf += 1;
            index += 2;
        } else {
            index += 1;
        }
    }
    if crlf > lf {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    }
}

/// Return the byte length (after BOM stripping) of a complete leading
/// frontmatter block, including its trailing breaks.
///
/// Intentional divergence from the legacy TS regex, retained from the NKO-012
/// spike envelope (DELIVERY §3 migration exception): the first complete closing
/// line ends the block. An immediately empty header (`---\n---`) closes at that
/// second line, so later horizontal rules stay in the body instead of being
/// swallowed by the optional group.
fn frontmatter_end(text: &str) -> Option<usize> {
    let after_open = if text.starts_with("---\r\n") {
        5
    } else if text.starts_with("---\n") {
        4
    } else {
        return None;
    };
    let mut line_start = after_open;
    loop {
        if text[line_start..].starts_with("---") {
            let after_closing = line_start + 3;
            if after_closing == text.len() {
                return Some(after_closing);
            }
            if text[after_closing..].starts_with("\r\n") || text[after_closing..].starts_with('\n')
            {
                let mut end = after_closing;
                loop {
                    if text[end..].starts_with("\r\n") {
                        end += 2;
                    } else if text[end..].starts_with('\n') {
                        end += 1;
                    } else {
                        break;
                    }
                }
                return Some(end);
            }
        }
        let newline = text[line_start..].find('\n')?;
        line_start += newline + 1;
    }
}
