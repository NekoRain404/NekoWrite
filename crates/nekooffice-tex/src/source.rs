//! Byte-preserving LaTeX source built from immutable shared pieces.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use crate::history::enforce_history_budget;
use crate::pieces::{
    BOM, Piece, assemble, byte_after, byte_before, canonical_view, common_prefix_scalars,
    common_suffix_scalars, normalize_callback, original_bytes, piece_from_original, replace_range,
    view_boundary_to_byte,
};

pub const MAX_SOURCE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_VIEW_SCALARS: usize = 4 * 1024 * 1024;
pub const MAX_UNDO_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_UNDO_ENTRIES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TexOpenError {
    InvalidUtf8 { valid_up_to: usize },
    NulUnsupported,
    SourceTooLarge,
    ViewTooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditRefusal {
    NulUnsupported,
    ViewTooLarge,
    SourceTooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditOutcome {
    Unchanged,
    Changed,
}

#[derive(Clone)]
pub(crate) struct SourceState {
    pub(crate) pieces: Vec<Piece>,
    pub(crate) bom: bool,
    pub(crate) byte_len: usize,
    pub(crate) view: Arc<str>,
    pub(crate) assembled: Arc<OnceLock<String>>,
}

/// A validated candidate produced without touching history. The caller may
/// then ask Workspace to record a revision before committing it.
///
/// Prepared edits belong to the exact source and state that produced them.
/// The caller must commit only to that same `TexSource` before any edit,
/// undo, redo or other commit changes its state; stale or cross-source values
/// are ignored rather than installed.
pub struct PreparedTexEdit {
    next: Option<SourceState>,
    source_id: u64,
    base_state: u64,
}

impl PreparedTexEdit {
    pub fn is_unchanged(&self) -> bool {
        self.next.is_none()
    }
}

/// One in-memory LaTeX source. It has no revision or dirty state; Workspace
/// owns those. History holds shared piece roots rather than copied bytes.
pub struct TexSource {
    source_id: u64,
    state_id: u64,
    pub(crate) current: SourceState,
    pub(crate) undo: Vec<SourceState>,
    pub(crate) redo: Vec<SourceState>,
}

impl core::fmt::Debug for TexSource {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("TexSource")
            .field("bytes", &self.current.byte_len)
            .field("view", &self.current.view)
            .field("undo", &self.undo.len())
            .field("redo", &self.redo.len())
            .finish()
    }
}

impl SourceState {
    fn from_original(source: &str, bom: bool, bytes: &[u8]) -> Self {
        let (view, _) = canonical_view(source, bom);
        let pieces = if bytes.len() > usize::from(bom) * BOM.len() {
            vec![piece_from_original(bytes, bom)]
        } else {
            Vec::new()
        };
        let assembled = Arc::new(OnceLock::new());
        let _ = assembled.set(source.to_owned());
        Self {
            pieces,
            bom,
            byte_len: bytes.len(),
            view: Arc::from(view),
            assembled,
        }
    }
}

impl TexSource {
    /// Parse exact source bytes. This is the shared import and blank path.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, TexOpenError> {
        let source = std::str::from_utf8(bytes).map_err(|error| TexOpenError::InvalidUtf8 {
            valid_up_to: error.valid_up_to(),
        })?;
        if source.contains('\0') {
            return Err(TexOpenError::NulUnsupported);
        }
        if source.len() > MAX_SOURCE_BYTES {
            return Err(TexOpenError::SourceTooLarge);
        }
        let bom = bytes.starts_with(BOM);
        let (view, _) = canonical_view(source, bom);
        if view.chars().count() > MAX_VIEW_SCALARS {
            return Err(TexOpenError::ViewTooLarge);
        }
        static NEXT_SOURCE_ID: AtomicU64 = AtomicU64::new(1);
        Ok(Self {
            source_id: NEXT_SOURCE_ID.fetch_add(1, Ordering::Relaxed),
            state_id: 0,
            current: SourceState::from_original(source, bom, bytes),
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn new_blank() -> Self {
        Self::from_bytes(b"").expect("the empty source is within every limit")
    }

    pub fn view(&self) -> &str {
        &self.current.view
    }

    pub fn bytes(&self) -> &[u8] {
        self.current
            .assembled
            .get_or_init(|| assemble(&self.current.pieces, self.current.bom))
            .as_bytes()
    }

    pub(crate) fn bump_state(&mut self) {
        self.state_id = self.state_id.wrapping_add(1);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Validate and build the next shared piece root without cloning history.
    pub fn prepare_change(&self, next: &str) -> Result<PreparedTexEdit, EditRefusal> {
        if next.contains('\0') {
            return Err(EditRefusal::NulUnsupported);
        }
        let normalized = normalize_callback(next);
        if normalized.chars().count() > MAX_VIEW_SCALARS {
            return Err(EditRefusal::ViewTooLarge);
        }
        if normalized.as_str() == self.current.view.as_ref() {
            return Ok(PreparedTexEdit {
                next: None,
                source_id: self.source_id,
                base_state: self.state_id,
            });
        }
        let old_view = &*self.current.view;
        let prefix = common_prefix_scalars(old_view, &normalized);
        let suffix = common_suffix_scalars(old_view, &normalized, prefix);
        let old_len = old_view.chars().count();
        let new_len = normalized.chars().count();
        let new_start = crate::pieces::scalar_byte_offset(&normalized, prefix);
        let new_end = crate::pieces::scalar_byte_offset(&normalized, new_len - suffix);

        let source_start = view_boundary_to_byte(&self.current.pieces, prefix);
        let source_end = view_boundary_to_byte(&self.current.pieces, old_len - suffix);
        let preferred_eol = nearest_original_eol(&self.current.pieces, source_start, source_end)
            .unwrap_or(OriginalEol::Lf);
        let source_before = byte_before(&self.current.pieces, source_start);
        let source_after = byte_after(&self.current.pieces, source_end);
        let mut inserted = convert_inserted_newlines(
            &normalized[new_start..new_end],
            preferred_eol,
            source_before,
            source_after,
        );
        if inserted.is_empty() && source_before == Some(b'\r') && source_after == Some(b'\n') {
            // Deleting the content between two distinct newlines would join a
            // CR and LF into one CRLF. Keep both logical newlines by placing
            // one terminator between the untouched original bytes.
            inserted.push('\r');
        }
        let byte_len = self
            .current
            .byte_len
            .checked_sub(source_end - source_start)
            .and_then(|length| length.checked_add(inserted.len()))
            .ok_or(EditRefusal::SourceTooLarge)?;
        if byte_len > MAX_SOURCE_BYTES {
            return Err(EditRefusal::SourceTooLarge);
        }
        let pieces = replace_range(
            &self.current.pieces,
            source_start,
            source_end,
            inserted.as_bytes(),
        );
        debug_assert_eq!(
            crate::pieces::canonical_from_pieces(&pieces),
            normalized,
            "canonical view must match the normalized callback"
        );
        Ok(PreparedTexEdit {
            source_id: self.source_id,
            base_state: self.state_id,
            next: Some(SourceState {
                pieces,
                bom: self.current.bom,
                byte_len,
                view: Arc::from(normalized),
                assembled: Arc::new(OnceLock::new()),
            }),
        })
    }

    /// Install a previously prepared candidate and record one undo snapshot.
    pub fn commit_prepared(&mut self, prepared: PreparedTexEdit) -> EditOutcome {
        if prepared.source_id != self.source_id || prepared.base_state != self.state_id {
            return EditOutcome::Unchanged;
        }
        let Some(next) = prepared.next else {
            return EditOutcome::Unchanged;
        };
        let previous = core::mem::replace(&mut self.current, next);
        self.state_id = self.state_id.wrapping_add(1);
        self.redo.clear();
        self.undo.push(previous);
        enforce_history_budget(self);
        EditOutcome::Changed
    }

    /// Apply the complete LF-normalized editor text as one atomic edit.
    pub fn apply_view_change(&mut self, next: &str) -> Result<EditOutcome, EditRefusal> {
        let prepared = self.prepare_change(next)?;
        Ok(self.commit_prepared(prepared))
    }
}

#[derive(Clone, Copy)]
enum OriginalEol {
    CrLf,
    Lf,
    Cr,
}

impl OriginalEol {
    fn bytes(self) -> &'static str {
        match self {
            Self::CrLf => "\r\n",
            Self::Lf => "\n",
            Self::Cr => "\r",
        }
    }
}

fn nearest_original_eol(
    pieces: &[Piece],
    delete_start: usize,
    delete_end: usize,
) -> Option<OriginalEol> {
    original_eol_before(pieces, delete_start).or_else(|| original_eol_after(pieces, delete_end))
}

fn original_eol_before(pieces: &[Piece], end: usize) -> Option<OriginalEol> {
    let mut last = None;
    let mut pending_cr = false;
    for (byte, original) in original_bytes(pieces).take(end) {
        if !original {
            if pending_cr {
                last = Some(OriginalEol::Cr);
                pending_cr = false;
            }
            continue;
        }
        match byte {
            b'\r' => {
                if pending_cr {
                    last = Some(OriginalEol::Cr);
                }
                pending_cr = true;
            }
            b'\n' => {
                last = Some(if pending_cr {
                    OriginalEol::CrLf
                } else {
                    OriginalEol::Lf
                });
                pending_cr = false;
            }
            _ => {
                if pending_cr {
                    last = Some(OriginalEol::Cr);
                    pending_cr = false;
                }
            }
        }
    }
    if pending_cr {
        last = Some(OriginalEol::Cr);
    }
    last
}

fn original_eol_after(pieces: &[Piece], start: usize) -> Option<OriginalEol> {
    let mut bytes = original_bytes(pieces).skip(start).peekable();
    while let Some((byte, original)) = bytes.next() {
        if !original {
            continue;
        }
        match byte {
            b'\r' => {
                if matches!(bytes.peek(), Some((b'\n', true))) {
                    return Some(OriginalEol::CrLf);
                }
                return Some(OriginalEol::Cr);
            }
            b'\n' => return Some(OriginalEol::Lf),
            _ => {}
        }
    }
    None
}

fn convert_inserted_newlines(
    text: &str,
    preferred: OriginalEol,
    source_before: Option<u8>,
    source_after: Option<u8>,
) -> String {
    if !text.contains('\n') {
        return text.to_owned();
    }
    // An inserted LF after an existing CR would collapse into one CRLF; an
    // inserted CR before an existing LF would do the same. Adjust only the
    // boundary cases needed to preserve the requested logical newlines.
    let prev_is_cr = text.starts_with('\n') && source_before == Some(b'\r');
    let next_is_lf = text.ends_with('\n') && source_after == Some(b'\n');
    let eol = match (preferred, prev_is_cr, next_is_lf) {
        (OriginalEol::CrLf, _, _) => OriginalEol::CrLf,
        (OriginalEol::Lf, false, _) => OriginalEol::Lf,
        (OriginalEol::Lf, true, false) => OriginalEol::Cr,
        (OriginalEol::Lf, true, true) => OriginalEol::CrLf,
        (OriginalEol::Cr, _, false) => OriginalEol::Cr,
        (OriginalEol::Cr, false, true) => OriginalEol::Lf,
        (OriginalEol::Cr, true, true) => OriginalEol::CrLf,
    };
    let replacement = eol.bytes();
    let mut bytes = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        if ch == '\n' {
            bytes.push_str(replacement);
        } else {
            bytes.push(ch);
        }
    }
    bytes
}
