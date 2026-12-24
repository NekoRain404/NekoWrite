//! Pure value model for one app-data recycle-bin entry. No IO or clock lives
//! here; the platform adapter supplies every identity, hash and timestamp.

pub const TRASH_SCHEMA: u32 = 1;

fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let byte = |pair: &[u8]| -> Option<u8> {
        let digit = |c: u8| match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        };
        Some((digit(pair[0])? << 4) | digit(pair[1])?)
    };
    let raw = text.as_bytes();
    let mut out = Vec::with_capacity(raw.len() / 2);
    for pair in 0..raw.len() / 2 {
        out.push(byte(&raw[pair * 2..pair * 2 + 2])?);
    }
    Some(out)
}

/// Path bytes are stored as lowercase hex so arbitrary Unix file names survive
/// JSON without lossy conversion. Display text is derived only at the UI edge.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathBytes(pub String);

impl PathBytes {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(hex_encode(bytes))
    }

    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        hex_decode(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootIdentity {
    pub dev: u64,
    pub ino: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryIdentity {
    pub dev: u64,
    pub ino: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceIdentity {
    pub dev: u64,
    pub ino: u64,
    pub size: u64,
    pub mtime_nanos: i128,
    pub mode: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digest(pub String);

impl Digest {
    pub fn from_bytes(bytes: &[u8; 32]) -> Self {
        Self(hex_encode(bytes))
    }

    pub fn to_bytes(&self) -> Option<[u8; 32]> {
        let raw = hex_decode(&self.0)?;
        raw.try_into().ok()
    }
}

/// Immutable first record. `original_parent` excludes the leaf; both are
/// relative to the authorized data root, never absolute host paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashXattr {
    pub name: PathBytes,
    pub value: PathBytes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashMeta {
    pub schema: u32,
    pub entry_id: String,
    pub data_root: RootIdentity,
    pub euid: u32,
    pub original_parent: Vec<PathBytes>,
    pub original_leaf: PathBytes,
    pub parent_identity: Option<DirectoryIdentity>,
    pub document_id: Option<String>,
    pub display_name: String,
    pub deleted_at_unix_secs: u64,
    pub source: SourceIdentity,
    pub payload_len: u64,
    pub payload_sha256: Digest,
    /// Extended attributes of the user source, preserved across move/restore.
    pub xattrs: Vec<TrashXattr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TempIdentity {
    pub dev: u64,
    pub ino: u64,
    pub size: u64,
    pub sha256: Digest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrashRecord {
    Captured,
    RetireIntent {
        quarantine_name: PathBytes,
        source: SourceIdentity,
        content_sha256: Digest,
    },
    RetireMismatch,
    RetireAborted,
    Retired,
    RestoreIntent {
        parent_components: Vec<PathBytes>,
        created_dirs: Vec<Vec<PathBytes>>,
        temp_name: PathBytes,
    },
    RestorePublishing {
        temp: TempIdentity,
    },
    RestorePublished,
    RestoreDirsCreated {
        dirs: Vec<CreatedDir>,
    },
    RestoreAborted,
    Restored,
    DeleteIntent,
    Deleted,
    NeedsAttention {
        reason: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrashState {
    Initial,
    Captured,
    RetireIntent,
    RetireMismatch,
    Retired,
    RestoreIntent,
    RestoreDirs,
    RestorePublishing,
    RestorePublished,
    Restored,
    DeleteIntent,
    Deleted,
    RetireAborted,
    RestoreAborted,
    NeedsAttention,
}

impl TrashState {
    pub fn is_listable(self) -> bool {
        matches!(
            self,
            Self::Captured | Self::RetireIntent | Self::Retired | Self::NeedsAttention
        )
    }

    pub fn is_retired(self) -> bool {
        self == Self::Retired
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatedDir {
    pub components: Vec<PathBytes>,
    pub dev: u64,
    pub ino: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreIntentData {
    pub parent_components: Vec<PathBytes>,
    pub created_dirs: Vec<Vec<PathBytes>>,
    pub temp_name: PathBytes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashView {
    pub meta: TrashMeta,
    pub state: TrashState,
    pub attention: Option<String>,
    pub quarantine: Option<Vec<u8>>,
    pub published_target_identity: Option<TempIdentity>,
    pub restore_intent: Option<RestoreIntentData>,
    pub created_dirs: Vec<CreatedDir>,
}

impl TrashView {
    pub fn restore_allowed(&self) -> bool {
        self.state == TrashState::Retired
    }

    pub fn delete_allowed(&self) -> bool {
        self.state == TrashState::Retired
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self.state, TrashState::Restored | TrashState::Deleted)
    }
}
