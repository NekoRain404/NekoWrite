//! Stable document and per-open identities, writer formats, active view and
//! immutable tab snapshots (NKO-102, continued from audited NKO-013).

use crate::save_binding::{OwnerGeneration, SaveTargetId};

/// Stable document identity. It survives closes, renames and reopens; per-open
/// state must use [`OpenId`] instead so stale receipts cannot cross sessions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DocumentId(String);

impl DocumentId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

impl From<&str> for DocumentId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// Per-open identity. Reopening the same document mints a fresh `OpenId`, so a
/// late ticket or composition token from the old open cannot reach the new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OpenId(pub(crate) u64);

/// Body revision. Every accepted body change advances it immediately, even
/// while a save captured an earlier revision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Revision(pub(crate) u64);

impl Revision {
    pub fn get(self) -> u64 {
        self.0
    }

    /// Checked so an exhausted revision refuses the change instead of wrapping
    /// into an already-saved revision.
    pub(crate) fn checked_incremented(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

/// Composition identity bound to one open document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InputToken(pub(crate) u64);

/// Close-prompt identity minted per round so an old answer cannot decide a new
/// round even when target and revision match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PromptToken(pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WriterFormat {
    Doc,
    Md,
    Mdx,
    Tex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriterMode {
    Doc,
    Markdown,
    Latex,
}

impl WriterFormat {
    /// MD and MDX share one Markdown mode but keep their source format identity.
    pub fn mode(self) -> WriterMode {
        match self {
            Self::Doc => WriterMode::Doc,
            Self::Md | Self::Mdx => WriterMode::Markdown,
            Self::Tex => WriterMode::Latex,
        }
    }
}

/// Session-level document kinds derived from the explicit format below.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocumentKind {
    Document,
    Note,
    Tex,
    Sheet,
    Slide,
    Pdf,
}

/// Single explicit format fact source for every tab. Writer formats keep their
/// source identity; Sheet, Slide and Pdf have no Writer representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocumentFormat {
    Writer(WriterFormat),
    Sheet,
    Slide,
    Pdf,
}

/// Explicit failure when a non-Writer format is forced toward Writer state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NonWriterFormat(pub DocumentFormat);

impl DocumentFormat {
    /// The one mapping from explicit formats to the six session kinds.
    pub fn kind(self) -> DocumentKind {
        match self {
            Self::Writer(WriterFormat::Doc) => DocumentKind::Document,
            Self::Writer(WriterFormat::Md | WriterFormat::Mdx) => DocumentKind::Note,
            Self::Writer(WriterFormat::Tex) => DocumentKind::Tex,
            Self::Sheet => DocumentKind::Sheet,
            Self::Slide => DocumentKind::Slide,
            Self::Pdf => DocumentKind::Pdf,
        }
    }

    /// Only Writer formats expose a WriterFormat, so non-Writer tabs cannot
    /// be rendered or edited as a fabricated Writer mode.
    pub fn writer(self) -> Option<WriterFormat> {
        match self {
            Self::Writer(format) => Some(format),
            Self::Sheet | Self::Slide | Self::Pdf => None,
        }
    }

    /// PDFs are open-only; the workspace refuses to mint a new PDF tab.
    pub fn allows_new(self) -> bool {
        !matches!(self, Self::Pdf)
    }
}

impl From<WriterFormat> for DocumentFormat {
    fn from(format: WriterFormat) -> Self {
        Self::Writer(format)
    }
}

impl TryFrom<DocumentFormat> for WriterFormat {
    type Error = NonWriterFormat;

    fn try_from(format: DocumentFormat) -> Result<Self, Self::Error> {
        format.writer().ok_or(NonWriterFormat(format))
    }
}

impl From<DocumentFormat> for DocumentKind {
    fn from(format: DocumentFormat) -> Self {
        format.kind()
    }
}

impl From<WriterFormat> for DocumentKind {
    fn from(format: WriterFormat) -> Self {
        DocumentFormat::from(format).kind()
    }
}

// Keeps existing `snapshot.format == WriterFormat::Md` callers comparing
// against the explicit format without duplicating a second format field.
impl PartialEq<WriterFormat> for DocumentFormat {
    fn eq(&self, other: &WriterFormat) -> bool {
        self.writer() == Some(*other)
    }
}

impl PartialEq<DocumentFormat> for WriterFormat {
    fn eq(&self, other: &DocumentFormat) -> bool {
        other == self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Templates,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveView {
    Page(Page),
    Document(OpenId),
}

/// Immutable view of one open tab; UI code reads this instead of internal state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabSnapshot {
    pub open: OpenId,
    pub doc_id: DocumentId,
    pub title: String,
    pub format: DocumentFormat,
    pub revision: Revision,
    pub saved_revision: Revision,
    pub target: Option<SaveTargetId>,
    pub owner: OwnerGeneration,
    pub dirty: bool,
    pub input_pending: bool,
    pub saving: bool,
    pub reconciling: bool,
}

impl TabSnapshot {
    /// Kind is derived on read instead of stored, so format stays the sole
    /// source of truth in the snapshot.
    pub fn kind(&self) -> DocumentKind {
        self.format.kind()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenResult {
    Opened(OpenId),
    Activated(OpenId),
    FormatConflict(OpenId, DocumentFormat, DocumentFormat),
    CreationNotAllowed(DocumentFormat),
    AlreadyOpen(OpenId),
    InputPending(OpenId),
    IdentityExhausted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoSuchTab(OpenId),
    InputPending(OpenId),
    AlreadyPending(OpenId),
    NotDirty(OpenId),
    AlreadySaving(crate::SaveTicket),
    StaleInput(OpenId),
    RevisionExhausted(OpenId),
    IdentityExhausted,
    NoSaveTarget(OpenId),
    SaveTargetMismatch(OpenId),
    Reconciling(OpenId),
    NotClean(OpenId),
    OwnerGenerationExhausted(OpenId),
}
