//! Tree DTOs for the NKO-106/107/119 read-only TeX project snapshot port.
//!
//! Pure validated data: no filesystem IO, path resolution or authority lives
//! here. Names keep raw bytes for lookup and ordering; display always goes
//! through `escaped_display`.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::os::unix::ffi::OsStrExt;

use super::TexProjectRelativePath;
use crate::root_inventory::escape_inventory_display;

pub const TEX_PROJECT_MAX_ENTRY_NAME_BYTES: usize = 255;
pub const TEX_PROJECT_MAX_TOTAL_NAME_BYTES: usize = 65_536;
pub const TEX_PROJECT_MAX_ENTRIES: usize = 512;
pub const TEX_PROJECT_MAX_SCANNED_ENTRIES: usize = 4096;
pub const TEX_PROJECT_MAX_DEPTH: usize = 8;
pub const TEX_PROJECT_MAX_SIGNATURE_BYTES: usize = 256;

macro_rules! finite_error {
    ($name:ty) => {
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{self:?}")
            }
        }
        impl std::error::Error for $name {}
    };
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TexProjectEntryName(OsString);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectEntryNameError {
    Empty,
    NulByte,
    Separator,
    CurrentDirectory,
    ParentDirectory,
    EntryNameTooLong,
}
finite_error!(TexProjectEntryNameError);

impl TexProjectEntryName {
    pub fn new(raw: impl Into<OsString>) -> Result<Self, TexProjectEntryNameError> {
        let raw = raw.into();
        let bytes = raw.as_bytes();
        if bytes.is_empty() {
            return Err(TexProjectEntryNameError::Empty);
        }
        if bytes.contains(&0) {
            return Err(TexProjectEntryNameError::NulByte);
        }
        if bytes.contains(&b'/') {
            return Err(TexProjectEntryNameError::Separator);
        }
        match bytes {
            b"." => return Err(TexProjectEntryNameError::CurrentDirectory),
            b".." => return Err(TexProjectEntryNameError::ParentDirectory),
            _ => {}
        }
        if bytes.len() > TEX_PROJECT_MAX_ENTRY_NAME_BYTES {
            return Err(TexProjectEntryNameError::EntryNameTooLong);
        }
        Ok(Self(raw))
    }

    pub fn as_os_str(&self) -> &OsStr {
        &self.0
    }

    pub fn escaped_display(&self) -> String {
        escape_inventory_display(&self.0)
    }
}

impl fmt::Debug for TexProjectEntryName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TexProjectEntryName(len={})", self.0.as_bytes().len())
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TexProjectFileSignature(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectFileSignatureError {
    Empty,
    TooLong,
}
finite_error!(TexProjectFileSignatureError);

impl TexProjectFileSignature {
    pub fn new(raw: impl Into<String>) -> Result<Self, TexProjectFileSignatureError> {
        let raw = raw.into();
        if raw.is_empty() {
            return Err(TexProjectFileSignatureError::Empty);
        }
        if raw.len() > TEX_PROJECT_MAX_SIGNATURE_BYTES {
            return Err(TexProjectFileSignatureError::TooLong);
        }
        Ok(Self(raw))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for TexProjectFileSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TexProjectFileSignature(len={})", self.0.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TexProjectEntryKind {
    Directory,
    RegularFile,
    Symlink,
    Fifo,
    Socket,
    BlockDevice,
    CharacterDevice,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TexProjectNode {
    name: TexProjectEntryName,
    kind: TexProjectEntryKind,
    size_bytes: Option<u64>,
    signature: Option<TexProjectFileSignature>,
    children: Vec<TexProjectNode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectNodeError {
    MissingSize,
    UnexpectedSize,
    MissingSignature,
    UnexpectedSignature,
    ChildrenOnNonDirectory,
}
finite_error!(TexProjectNodeError);

impl TexProjectNode {
    pub fn new(
        name: TexProjectEntryName,
        kind: TexProjectEntryKind,
        size_bytes: Option<u64>,
        signature: Option<TexProjectFileSignature>,
        children: Vec<TexProjectNode>,
    ) -> Result<Self, TexProjectNodeError> {
        match (kind, size_bytes, signature.is_some()) {
            (TexProjectEntryKind::RegularFile, None, _) => {
                return Err(TexProjectNodeError::MissingSize);
            }
            (TexProjectEntryKind::RegularFile, Some(_), false) => {
                return Err(TexProjectNodeError::MissingSignature);
            }
            (TexProjectEntryKind::RegularFile, Some(_), true) => {}
            (_, Some(_), _) => return Err(TexProjectNodeError::UnexpectedSize),
            (_, None, true) => return Err(TexProjectNodeError::UnexpectedSignature),
            (_, None, false) => {}
        }
        if kind != TexProjectEntryKind::Directory && !children.is_empty() {
            return Err(TexProjectNodeError::ChildrenOnNonDirectory);
        }
        Ok(Self {
            name,
            kind,
            size_bytes,
            signature,
            children,
        })
    }

    pub fn name(&self) -> &TexProjectEntryName {
        &self.name
    }

    pub fn kind(&self) -> TexProjectEntryKind {
        self.kind
    }

    pub fn size_bytes(&self) -> Option<u64> {
        self.size_bytes
    }

    pub fn signature(&self) -> Option<&TexProjectFileSignature> {
        self.signature.as_ref()
    }

    pub fn children(&self) -> &[TexProjectNode] {
        &self.children
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectTruncation {
    EntryLimit,
    ScannedEntryLimit,
    EntryNameTooLong,
    TotalNameBytes,
    DepthLimit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TexProjectTree {
    entries: Vec<TexProjectNode>,
    truncated: Option<TexProjectTruncation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexProjectTreeError {
    TooManyEntries,
    TooManyNameBytes,
    DepthExceeded,
    DuplicateName,
    Unsorted,
    EntryLimitMismatch,
}
finite_error!(TexProjectTreeError);

#[derive(Debug, PartialEq, Eq)]
pub enum TexProjectLookup<'a> {
    Found(&'a TexProjectNode),
    Missing,
    NotDirectory,
    UnsafeIntermediate,
}

struct TreeSummary {
    count: usize,
    name_bytes: usize,
    max_depth: u8,
}

fn summarize_nodes(
    nodes: &[TexProjectNode],
    depth: u8,
    summary: &mut TreeSummary,
) -> Result<(), TexProjectTreeError> {
    if depth > TEX_PROJECT_MAX_DEPTH as u8 {
        return Err(TexProjectTreeError::DepthExceeded);
    }
    let mut previous: Option<&[u8]> = None;
    for node in nodes {
        let bytes = node.name.as_os_str().as_bytes();
        if let Some(prev) = previous {
            match prev.cmp(bytes) {
                std::cmp::Ordering::Equal => return Err(TexProjectTreeError::DuplicateName),
                std::cmp::Ordering::Less => {}
                std::cmp::Ordering::Greater => return Err(TexProjectTreeError::Unsorted),
            }
        }
        previous = Some(bytes);
        summary.count = summary
            .count
            .checked_add(1)
            .ok_or(TexProjectTreeError::TooManyEntries)?;
        if summary.count > TEX_PROJECT_MAX_ENTRIES {
            return Err(TexProjectTreeError::TooManyEntries);
        }
        summary.name_bytes = summary
            .name_bytes
            .checked_add(bytes.len())
            .ok_or(TexProjectTreeError::TooManyNameBytes)?;
        if summary.name_bytes > TEX_PROJECT_MAX_TOTAL_NAME_BYTES {
            return Err(TexProjectTreeError::TooManyNameBytes);
        }
        summary.max_depth = summary.max_depth.max(depth);
        if !node.children.is_empty() {
            summarize_nodes(&node.children, depth + 1, summary)?;
        }
    }
    Ok(())
}

impl TexProjectTree {
    pub fn new(
        entries: Vec<TexProjectNode>,
        truncated: Option<TexProjectTruncation>,
    ) -> Result<Self, TexProjectTreeError> {
        let mut summary = TreeSummary {
            count: 0,
            name_bytes: 0,
            max_depth: 0,
        };
        summarize_nodes(&entries, 1, &mut summary)?;
        if truncated == Some(TexProjectTruncation::EntryLimit)
            && summary.count != TEX_PROJECT_MAX_ENTRIES
        {
            return Err(TexProjectTreeError::EntryLimitMismatch);
        }
        Ok(Self { entries, truncated })
    }

    pub fn entries(&self) -> &[TexProjectNode] {
        &self.entries
    }

    pub fn truncated(&self) -> Option<TexProjectTruncation> {
        self.truncated
    }

    pub fn lookup(&self, relative: &TexProjectRelativePath) -> TexProjectLookup<'_> {
        let mut current = &self.entries;
        let segments = relative.segments();
        for (index, segment) in segments.iter().enumerate() {
            let bytes = segment.as_bytes();
            let Some(node) = current
                .iter()
                .find(|node| node.name.as_os_str().as_bytes() == bytes)
            else {
                return TexProjectLookup::Missing;
            };
            if index + 1 == segments.len() {
                return TexProjectLookup::Found(node);
            }
            match node.kind {
                TexProjectEntryKind::Directory => current = &node.children,
                TexProjectEntryKind::Symlink => return TexProjectLookup::UnsafeIntermediate,
                _ => return TexProjectLookup::NotDirectory,
            }
        }
        TexProjectLookup::Missing
    }
}

fn max_depth_of(nodes: &[TexProjectNode], depth: u8) -> u8 {
    nodes.iter().fold(0, |acc, node| {
        let child = if node.children.is_empty() {
            depth
        } else {
            max_depth_of(&node.children, depth + 1)
        };
        acc.max(child)
    })
}

impl TexProjectTree {
    pub fn entry_count(&self) -> usize {
        fn count(nodes: &[TexProjectNode]) -> usize {
            nodes
                .iter()
                .map(|node| 1 + count(&node.children))
                .sum::<usize>()
        }
        count(&self.entries)
    }

    pub fn total_name_bytes(&self) -> usize {
        fn sum(nodes: &[TexProjectNode]) -> usize {
            nodes
                .iter()
                .map(|node| node.name.as_os_str().as_bytes().len() + sum(&node.children))
                .sum::<usize>()
        }
        sum(&self.entries)
    }

    pub fn max_depth(&self) -> u8 {
        max_depth_of(&self.entries, 1)
    }
}
