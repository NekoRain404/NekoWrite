//! Pure cold-start pending-open intents: CLI parsing, request IDs, FIFO state
//! and bounded presentation helpers. Nothing here opens files, probes paths,
//! drains intents or persists anything.

mod display;

pub use display::{MAX_DISPLAY_PATH_CHARS, bounded_display_path};

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// Maximum rejection hints kept; the rejected total is reported separately.
pub const MAX_REJECTION_HINTS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingOpenIntent {
    request_id: u64,
    path: PathBuf,
}

impl PendingOpenIntent {
    pub fn new(request_id: u64, path: impl Into<PathBuf>) -> Self {
        Self {
            request_id,
            path: path.into(),
        }
    }

    pub fn request_id(&self) -> u64 {
        self.request_id
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingOpenRejectionKind {
    UnsupportedNewWindow,
    UnsupportedOption,
    UriScheme,
    EmptyArgument,
    NulByte,
    RelativeWithoutAbsoluteCwd,
}

impl PendingOpenRejectionKind {
    pub fn message(self) -> &'static str {
        match self {
            Self::UnsupportedNewWindow => "--new-window is not supported",
            Self::UnsupportedOption => "options are not supported",
            Self::UriScheme => "URI scheme arguments are not supported",
            Self::EmptyArgument => "empty argument",
            Self::NulByte => "argument contains a NUL byte",
            Self::RelativeWithoutAbsoluteCwd => "relative path needs an absolute working directory",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingOpenRejection {
    position: usize,
    kind: PendingOpenRejectionKind,
}

impl PendingOpenRejection {
    pub fn position(&self) -> usize {
        self.position
    }

    pub fn kind(&self) -> PendingOpenRejectionKind {
        self.kind
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingOpenSnapshot {
    intents: Vec<PendingOpenIntent>,
    rejections: Vec<PendingOpenRejection>,
    rejected_total: usize,
}

impl PendingOpenSnapshot {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn intents(&self) -> &[PendingOpenIntent] {
        &self.intents
    }

    pub fn rejections(&self) -> &[PendingOpenRejection] {
        &self.rejections
    }

    pub fn rejected_total(&self) -> usize {
        self.rejected_total
    }

    pub fn has_content(&self) -> bool {
        !self.intents.is_empty() || self.rejected_total > 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnqueueError {
    ZeroRequestId,
    DuplicateRequestId,
}

impl fmt::Display for EnqueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroRequestId => "request ID must be non-zero",
            Self::DuplicateRequestId => "request ID was already used",
        })
    }
}

impl std::error::Error for EnqueueError {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingOpenState {
    queue: Vec<PendingOpenIntent>,
    // Every ID ever accepted stays here, including cancelled ones, so a
    // replayed or delayed request ID is rejected instead of opening twice.
    seen_ids: BTreeSet<u64>,
    rejections: Vec<PendingOpenRejection>,
    rejected_total: usize,
}

impl PendingOpenState {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Snapshots are produced by `parse_invocation` (or `empty`), which
    /// guarantees non-zero unique request IDs, so the state can adopt them
    /// directly without filtering or swallowing errors.
    pub fn from_snapshot(snapshot: PendingOpenSnapshot) -> Self {
        let PendingOpenSnapshot {
            intents,
            rejections,
            rejected_total,
        } = snapshot;
        debug_assert!(intents.iter().all(|intent| intent.request_id != 0));
        let seen_ids = intents.iter().map(|intent| intent.request_id).collect();
        Self {
            queue: intents,
            seen_ids,
            rejections,
            rejected_total,
        }
    }

    pub fn enqueue(&mut self, intent: PendingOpenIntent) -> Result<(), EnqueueError> {
        if intent.request_id == 0 {
            return Err(EnqueueError::ZeroRequestId);
        }
        if !self.seen_ids.insert(intent.request_id) {
            return Err(EnqueueError::DuplicateRequestId);
        }
        self.queue.push(intent);
        Ok(())
    }

    pub fn cancel(&mut self, request_id: u64) -> bool {
        let Some(index) = self
            .queue
            .iter()
            .position(|intent| intent.request_id == request_id)
        else {
            return false;
        };
        self.queue.remove(index);
        true
    }

    pub fn count(&self) -> usize {
        self.queue.len()
    }

    pub fn first(&self) -> Option<&PendingOpenIntent> {
        self.queue.first()
    }

    pub fn rejections(&self) -> &[PendingOpenRejection] {
        &self.rejections
    }

    pub fn rejected_total(&self) -> usize {
        self.rejected_total
    }

    pub fn has_content(&self) -> bool {
        !self.queue.is_empty() || self.rejected_total > 0
    }
}

/// A cancel action bound to the request ID rendered when it was made.
/// Applying it later only removes that request, never a newer first intent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingCancelAction {
    request_id: u64,
}

impl PendingCancelAction {
    pub fn for_first(state: &PendingOpenState) -> Option<Self> {
        state.first().map(|intent| Self {
            request_id: intent.request_id(),
        })
    }

    pub fn request_id(self) -> u64 {
        self.request_id
    }

    pub fn apply(self, state: &mut PendingOpenState) -> bool {
        state.cancel(self.request_id)
    }
}

fn record_rejection(
    rejections: &mut Vec<PendingOpenRejection>,
    rejected_total: &mut usize,
    position: usize,
    kind: PendingOpenRejectionKind,
) {
    *rejected_total += 1;
    if kind == PendingOpenRejectionKind::UnsupportedNewWindow {
        // The explicit --new-window hint must survive the bound even after
        // several unknown options: replace the oldest generic hint.
        if rejections.len() == MAX_REJECTION_HINTS
            && !rejections.iter().any(|rejection| rejection.kind == kind)
        {
            rejections.remove(0);
        }
        if rejections.len() < MAX_REJECTION_HINTS
            && !rejections
                .iter()
                .any(|rejection| rejection.kind == kind && rejection.position == position)
        {
            rejections.push(PendingOpenRejection { position, kind });
        }
        return;
    }
    if rejections.len() < MAX_REJECTION_HINTS {
        rejections.push(PendingOpenRejection { position, kind });
    }
}

/// URI scheme per RFC 3986: `ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ) ":"`.
fn looks_like_uri_scheme(bytes: &[u8]) -> bool {
    let Some(&first) = bytes.first() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    for &byte in &bytes[1..] {
        if byte == b':' {
            return true;
        }
        if !(byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.')) {
            return false;
        }
    }
    false
}

fn join_relative_cwd(cwd: &[u8], relative: &[u8]) -> PathBuf {
    let mut bytes = Vec::with_capacity(cwd.len() + 1 + relative.len());
    bytes.extend_from_slice(cwd);
    if !cwd.ends_with(b"/") {
        bytes.push(b'/');
    }
    // Raw concatenation keeps `.`, `..` and non-UTF-8 bytes untouched.
    bytes.extend_from_slice(relative);
    PathBuf::from(OsString::from_vec(bytes))
}

/// Parse the process invocation arguments once at the cold-start boundary.
///
/// All arguments are validated before any intent is produced: one error
/// leaves the whole batch empty. Paths are stored as raw Linux bytes; relative
/// operands are joined only with an absolute working directory.
pub fn parse_invocation(args: &[OsString], cwd: Option<&Path>) -> PendingOpenSnapshot {
    let cwd_bytes = cwd.map(|path| path.as_os_str().as_bytes());
    let absolute_cwd = cwd_bytes.filter(|bytes| bytes.first() == Some(&b'/'));
    let mut operands: Vec<PathBuf> = Vec::new();
    let mut rejections: Vec<PendingOpenRejection> = Vec::new();
    let mut rejected_total = 0usize;
    let mut options_open = true;

    for (index, arg) in args.iter().enumerate() {
        let position = index + 1;
        let bytes = arg.as_bytes();
        if bytes.contains(&0) {
            record_rejection(
                &mut rejections,
                &mut rejected_total,
                position,
                PendingOpenRejectionKind::NulByte,
            );
            continue;
        }
        if options_open {
            if bytes == b"--" {
                options_open = false;
                continue;
            }
            if bytes.first() == Some(&b'-') {
                let kind = if bytes == b"--new-window" {
                    PendingOpenRejectionKind::UnsupportedNewWindow
                } else {
                    PendingOpenRejectionKind::UnsupportedOption
                };
                record_rejection(&mut rejections, &mut rejected_total, position, kind);
                continue;
            }
        }
        if bytes.is_empty() {
            record_rejection(
                &mut rejections,
                &mut rejected_total,
                position,
                PendingOpenRejectionKind::EmptyArgument,
            );
            continue;
        }
        if looks_like_uri_scheme(bytes) {
            record_rejection(
                &mut rejections,
                &mut rejected_total,
                position,
                PendingOpenRejectionKind::UriScheme,
            );
            continue;
        }
        if bytes.first() == Some(&b'/') {
            operands.push(PathBuf::from(arg));
        } else if let Some(base) = absolute_cwd {
            operands.push(join_relative_cwd(base, bytes));
        } else {
            record_rejection(
                &mut rejections,
                &mut rejected_total,
                position,
                PendingOpenRejectionKind::RelativeWithoutAbsoluteCwd,
            );
        }
    }

    if rejected_total > 0 {
        return PendingOpenSnapshot {
            intents: Vec::new(),
            rejections,
            rejected_total,
        };
    }
    let intents = operands
        .into_iter()
        .enumerate()
        .map(|(index, path)| PendingOpenIntent {
            request_id: index as u64 + 1,
            path,
        })
        .collect();
    PendingOpenSnapshot {
        intents,
        rejections,
        rejected_total: 0,
    }
}
