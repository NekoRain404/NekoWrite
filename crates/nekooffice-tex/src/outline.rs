//! Lexical outline of a canonical LaTeX source view: a navigation aid, never TeX
//! parsing or project/compiler authority; malformed candidates resume after the control word.

pub const MAX_OUTLINE_ENTRIES: usize = 512;
pub const MAX_OUTLINE_LABEL_SCALARS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutlineKind {
    Part,
    Chapter,
    Section,
    Subsection,
    Subsubsection,
    Input,
    Include,
}

impl OutlineKind {
    pub const fn depth(self) -> u8 {
        match self {
            Self::Part => 0,
            Self::Chapter => 1,
            Self::Section | Self::Input | Self::Include => 2,
            Self::Subsection => 3,
            Self::Subsubsection => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineEntry {
    pub kind: OutlineKind,
    pub label: String,
    pub start_utf16: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TexOutline {
    pub entries: Vec<OutlineEntry>,
    pub truncated: bool,
}

const UNKNOWN: usize = usize::MAX;
const FAILED: usize = usize::MAX - 1;
const COMMANDS: [(&str, OutlineKind); 7] = [
    ("part", OutlineKind::Part),
    ("chapter", OutlineKind::Chapter),
    ("section", OutlineKind::Section),
    ("subsection", OutlineKind::Subsection),
    ("subsubsection", OutlineKind::Subsubsection),
    ("input", OutlineKind::Input),
    ("include", OutlineKind::Include),
];

pub fn outline(view: &str) -> TexOutline {
    let chars: Vec<char> = view.chars().collect();
    let mut scan = OutlineScan {
        chars: &chars,
        brace: vec![UNKNOWN; chars.len()],
        bracket: vec![UNKNOWN; chars.len()],
    };
    let mut entries = Vec::new();
    let mut truncated = false;
    let mut index = 0;
    let mut utf16 = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '\\' {
            if chars
                .get(index + 1)
                .is_some_and(|next| next.is_ascii_alphabetic())
            {
                let mut end = index + 2;
                while end < chars.len() && chars[end].is_ascii_alphabetic() {
                    end += 1;
                }
                let parsed = kind_of(&chars[index + 1..end])
                    .and_then(|kind| scan.command_end(kind, end).map(|stop| (kind, stop)));
                if let Some((kind, stop)) = parsed {
                    if entries.len() >= MAX_OUTLINE_ENTRIES {
                        truncated = true;
                        break;
                    }
                    entries.push(OutlineEntry {
                        kind,
                        label: fold_label(&chars, index, stop),
                        start_utf16: u32::try_from(utf16).unwrap_or(u32::MAX),
                    });
                    advance(&chars, &mut utf16, index, stop);
                    index = stop;
                    continue;
                }
                advance(&chars, &mut utf16, index, end);
                index = end;
                continue;
            }
            let stop = (index + 2).min(chars.len());
            advance(&chars, &mut utf16, index, stop);
            index = stop;
            continue;
        }
        if ch == '%' {
            while index < chars.len() && chars[index] != '\n' {
                utf16 += chars[index].len_utf16();
                index += 1;
            }
            continue;
        }
        utf16 += ch.len_utf16();
        index += 1;
    }
    TexOutline { entries, truncated }
}

fn advance(chars: &[char], utf16: &mut usize, from: usize, to: usize) {
    *utf16 += chars[from..to].iter().map(|c| c.len_utf16()).sum::<usize>();
}

fn kind_of(word: &[char]) -> Option<OutlineKind> {
    COMMANDS
        .iter()
        .find_map(|&(name, kind)| word.iter().copied().eq(name.chars()).then_some(kind))
}

struct OutlineScan<'a> {
    chars: &'a [char],
    brace: Vec<usize>,
    bracket: Vec<usize>,
}

impl OutlineScan<'_> {
    fn skip_ws(&self, mut at: usize) -> usize {
        while matches!(self.chars.get(at), Some(' ' | '\t' | '\n')) {
            at += 1;
        }
        at
    }

    fn command_end(&mut self, kind: OutlineKind, at: usize) -> Option<usize> {
        let mut at = self.skip_ws(at);
        if !matches!(kind, OutlineKind::Input | OutlineKind::Include) {
            if self.chars.get(at) == Some(&'*') {
                at = self.skip_ws(at + 1);
            }
            if self.chars.get(at) == Some(&'[') {
                let end = self.group_end(at, true)?;
                at = self.skip_ws(end);
            }
        }
        if self.chars.get(at) == Some(&'{') {
            self.group_end(at, false)
        } else {
            None
        }
    }

    /// Balanced `{...}` or nested `[...]` (where braces also balance); escapes
    /// skip a scalar, an unescaped `%` invalidates the candidate, and resolved
    /// or failed openers are cached so malformed repeats stay linear.
    fn group_end(&mut self, start: usize, bracket: bool) -> Option<usize> {
        let chars = self.chars;
        let cache = if bracket {
            &mut self.bracket
        } else {
            &mut self.brace
        };
        let cached = cache[start];
        if cached != UNKNOWN {
            return (cached != FAILED).then_some(cached);
        }
        let opener = if bracket { '[' } else { '{' };
        let mut stack = vec![(start, opener)];
        let mut at = start + 1;
        while at < chars.len() {
            let ch = chars[at];
            if ch == '\\' {
                at += 2;
                continue;
            }
            if ch == '%' {
                break;
            }
            let expected = match ch {
                '[' if bracket => {
                    stack.push((at, '['));
                    at += 1;
                    continue;
                }
                '{' => {
                    stack.push((at, '{'));
                    at += 1;
                    continue;
                }
                ']' if bracket => '[',
                '}' => '{',
                _ => {
                    at += 1;
                    continue;
                }
            };
            let Some((open, kind)) = stack.pop() else {
                break;
            };
            if kind != expected {
                cache[open] = FAILED;
                break;
            }
            if kind == opener {
                cache[open] = at + 1;
                if stack.is_empty() {
                    return Some(at + 1);
                }
            }
            at += 1;
        }
        for &(open, kind) in &stack {
            if !bracket || kind == '[' {
                cache[open] = FAILED;
            }
        }
        None
    }
}

fn fold_label(chars: &[char], start: usize, end: usize) -> String {
    let mut folded = String::new();
    let mut pending_space = false;
    for &ch in &chars[start..end] {
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space && !folded.is_empty() {
            folded.push(' ');
        }
        pending_space = false;
        folded.push(ch);
    }
    if folded.chars().count() > MAX_OUTLINE_LABEL_SCALARS {
        let mut clipped: String = folded.chars().take(MAX_OUTLINE_LABEL_SCALARS - 1).collect();
        clipped.push('…');
        clipped
    } else {
        folded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanner_is_pure_and_depths_are_frozen() {
        let view = "\\section{A}\n%\\part{B}\n\\include{c}";
        let result = outline(view);
        assert_eq!(result.entries.len(), 2);
        assert_eq!(result.entries[0].kind.depth(), 2);
        assert_eq!(OutlineKind::Subsubsection.depth(), 4);
    }
}
