//! Immutable source pieces and canonical editor-view mapping.
//!
//! Original and inserted chunks are shared by Arc. Splits and history
//! snapshots copy only piece references, never the source bytes. Pieces are
//! split only at canonical scalar boundaries, so no CRLF pair is divided.

use std::sync::Arc;

pub(crate) const BOM: &[u8] = b"\xEF\xBB\xBF";

#[derive(Clone)]
pub(crate) struct Piece {
    pub(crate) bytes: Arc<[u8]>,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) original: bool,
}

impl Piece {
    pub(crate) fn len(&self) -> usize {
        self.end - self.start
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes[self.start..self.end]
    }
}

pub(crate) fn piece_from_original(bytes: &[u8], bom: bool) -> Piece {
    let start = if bom { BOM.len() } else { 0 };
    Piece {
        bytes: Arc::from(bytes.to_vec()),
        start,
        end: bytes.len(),
        original: true,
    }
}

pub(crate) fn piece_from_inserted(bytes: &[u8]) -> Piece {
    Piece {
        bytes: Arc::from(bytes.to_vec()),
        start: 0,
        end: bytes.len(),
        original: false,
    }
}

pub(crate) fn source_len(pieces: &[Piece]) -> usize {
    pieces.iter().map(Piece::len).sum()
}

pub(crate) fn assemble(pieces: &[Piece], bom: bool) -> String {
    let capacity = source_len(pieces) + usize::from(bom) * BOM.len();
    let mut bytes = Vec::with_capacity(capacity);
    if bom {
        bytes.extend_from_slice(BOM);
    }
    for piece in pieces {
        bytes.extend_from_slice(piece.bytes());
    }
    String::from_utf8(bytes).expect("pieces preserve validated UTF-8")
}

/// Build the canonical view and one source byte offset per view boundary.
pub(crate) fn canonical_view(source: &str, bom: bool) -> (String, Vec<usize>) {
    let bytes = source.as_bytes();
    let start = if bom { BOM.len() } else { 0 };
    let mut view = String::new();
    let mut boundaries = vec![start];
    let mut at = start;
    while at < bytes.len() {
        if bytes[at] == b'\r' {
            if bytes.get(at + 1) == Some(&b'\n') {
                at += 2;
            } else {
                at += 1;
            }
            view.push('\n');
            boundaries.push(at);
        } else {
            let ch = source[at..]
                .chars()
                .next()
                .expect("validated UTF-8 has a character");
            view.push(ch);
            at += ch.len_utf8();
            boundaries.push(at);
        }
    }
    (view, boundaries)
}

/// Normalize callback text into the editor's LF-only view.
pub(crate) fn normalize_callback(next: &str) -> String {
    let mut normalized = String::with_capacity(next.len());
    let mut chars = next.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            normalized.push('\n');
        } else {
            normalized.push(ch);
        }
    }
    normalized
}

pub(crate) fn common_prefix_scalars(left: &str, right: &str) -> usize {
    left.chars()
        .zip(right.chars())
        .take_while(|(a, b)| a == b)
        .count()
}

pub(crate) fn common_suffix_scalars(left: &str, right: &str, prefix_scalars: usize) -> usize {
    let left_remaining = left.chars().count().saturating_sub(prefix_scalars);
    let right_remaining = right.chars().count().saturating_sub(prefix_scalars);
    left.chars()
        .rev()
        .zip(right.chars().rev())
        .take(left_remaining.min(right_remaining))
        .take_while(|(a, b)| a == b)
        .count()
}

pub(crate) fn scalar_byte_offset(text: &str, count: usize) -> usize {
    text.char_indices()
        .nth(count)
        .map_or(text.len(), |(offset, _)| offset)
}

fn utf8_width(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

/// Map a canonical view scalar boundary to a body byte offset.
///
/// Scanning is continuous across piece boundaries so an original CR at the
/// end of one piece and LF at the start of the next form one newline.
pub(crate) fn view_boundary_to_byte(pieces: &[Piece], wanted_scalars: usize) -> usize {
    if wanted_scalars == 0 {
        return 0;
    }
    let mut bytes = pieces
        .iter()
        .flat_map(|piece| piece.bytes().iter().copied())
        .peekable();
    let mut offset = 0;
    let mut scalars = 0;
    while let Some(first) = bytes.next() {
        if first == b'\r' {
            offset += 1;
            if bytes.peek() == Some(&b'\n') {
                bytes.next();
                offset += 1;
            }
        } else {
            let width = utf8_width(first);
            offset += 1;
            for _ in 1..width {
                let _ = bytes.next();
                offset += 1;
            }
        }
        scalars += 1;
        if scalars == wanted_scalars {
            return offset;
        }
    }
    offset
}

fn split_at(pieces: &[Piece], offset: usize) -> (Vec<Piece>, Vec<Piece>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut at = 0;
    for piece in pieces {
        let end = at + piece.len();
        if end <= offset {
            left.push(piece.clone());
        } else if at >= offset {
            right.push(piece.clone());
        } else {
            let local = offset - at;
            left.push(Piece {
                start: piece.start,
                end: piece.start + local,
                ..piece.clone()
            });
            right.push(Piece {
                start: piece.start + local,
                end: piece.end,
                ..piece.clone()
            });
        }
        at = end;
    }
    (left, right)
}

pub(crate) fn replace_range(
    pieces: &[Piece],
    start: usize,
    end: usize,
    inserted: &[u8],
) -> Vec<Piece> {
    let (prefix, rest) = split_at(pieces, start);
    let (_, suffix) = split_at(&rest, end - start);
    let mut result = prefix;
    if !inserted.is_empty() {
        push_piece(&mut result, piece_from_inserted(inserted));
    }
    for piece in suffix {
        push_piece(&mut result, piece);
    }
    result
}

fn push_piece(pieces: &mut Vec<Piece>, piece: Piece) {
    if piece.len() == 0 {
        return;
    }
    if let Some(previous) = pieces.last_mut()
        && previous.original == piece.original
        && Arc::ptr_eq(&previous.bytes, &piece.bytes)
        && previous.end == piece.start
    {
        previous.end = piece.end;
        return;
    }
    pieces.push(piece);
}

pub(crate) fn byte_before(pieces: &[Piece], offset: usize) -> Option<u8> {
    pieces
        .iter()
        .flat_map(|piece| piece.bytes().iter().copied())
        .take(offset)
        .last()
}

pub(crate) fn byte_after(pieces: &[Piece], offset: usize) -> Option<u8> {
    pieces
        .iter()
        .flat_map(|piece| piece.bytes().iter().copied())
        .nth(offset)
}

pub(crate) fn original_bytes(pieces: &[Piece]) -> impl Iterator<Item = (u8, bool)> + '_ {
    pieces.iter().flat_map(|piece| {
        let original = piece.original;
        piece
            .bytes()
            .iter()
            .copied()
            .map(move |byte| (byte, original))
    })
}

pub(crate) fn canonical_from_pieces(pieces: &[Piece]) -> String {
    let mut view = String::new();
    let mut bytes = pieces
        .iter()
        .flat_map(|piece| piece.bytes().iter().copied())
        .peekable();
    while let Some(first) = bytes.next() {
        if first == b'\r' {
            if bytes.peek() == Some(&b'\n') {
                bytes.next();
            }
            view.push('\n');
        } else {
            let width = utf8_width(first);
            let mut buffer = [0u8; 4];
            buffer[0] = first;
            for slot in buffer.iter_mut().take(width).skip(1) {
                *slot = bytes.next().expect("valid UTF-8 piece sequence");
            }
            view.push_str(
                std::str::from_utf8(&buffer[..width]).expect("pieces preserve validated UTF-8"),
            );
        }
    }
    view
}
