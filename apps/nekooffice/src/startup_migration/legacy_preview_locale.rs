//! Structured display projection for the read-only legacy folder preview.
//! Values stay typed until render time so live locale switches never reuse
//! pre-rendered English labels; names/errors/paths are deliberately excluded.

use nekooffice_localization::{Message, MessageId};
use nekooffice_migration::{
    LegacyInventorySummary, LegacyInventoryTypeCounts, RootInventoryEntryKind,
    RootInventorySizeTotal,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LegacyPreviewEntryRow {
    pub(super) index: usize,
    pub(super) key: String,
    pub(super) name: String,
    pub(super) kind: RootInventoryEntryKind,
    pub(super) size_bytes: Option<u64>,
}

impl LegacyPreviewEntryRow {
    pub(super) fn kind_message(&self) -> Message {
        kind_message(self.kind)
    }

    pub(super) fn size_message(&self) -> Message {
        match (self.kind, self.size_bytes) {
            (RootInventoryEntryKind::RegularFile, Some(bytes)) => Message::with_text(
                MessageId::LegacyPreviewEntrySize,
                "bytes",
                bytes.to_string(),
            ),
            _ => Message::new(MessageId::LegacyPreviewEntrySizeNotShown),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LegacyPreviewSummaryModel {
    pub(super) entry_count: usize,
    pub(super) truncated: bool,
    pub(super) type_counts: LegacyInventoryTypeCounts,
    pub(super) size_total: RootInventorySizeTotal,
    pub(super) show_empty: bool,
    pub(super) show_truncated: bool,
    pub(super) show_symlink_note: bool,
    pub(super) show_special_note: bool,
    pub(super) entries: Vec<LegacyPreviewEntryRow>,
}

impl LegacyPreviewSummaryModel {
    pub(super) fn from_summary(summary: &LegacyInventorySummary) -> Self {
        let entry_count = summary.entry_count();
        let truncated = summary.truncated().is_some();
        // The getter returns a reference; the counts value is Copy and must
        // not keep a reference to the validated summary after projection.
        let type_counts = *summary.type_counts();
        let entries = summary
            .entries()
            .iter()
            .enumerate()
            .map(|(index, entry)| LegacyPreviewEntryRow {
                index,
                key: format!("{index}:{}", entry.display_name()),
                name: entry.display_name().to_owned(),
                kind: entry.kind(),
                size_bytes: entry.size_bytes(),
            })
            .collect();
        Self {
            entry_count,
            truncated,
            type_counts,
            size_total: summary.size_total(),
            show_empty: !truncated && entry_count == 0,
            show_truncated: truncated,
            show_symlink_note: type_counts.symlinks() > 0,
            show_special_note: type_counts.fifos() > 0
                || type_counts.sockets() > 0
                || type_counts.block_devices() > 0
                || type_counts.character_devices() > 0
                || type_counts.unknown() > 0,
            entries,
        }
    }

    pub(super) fn count_message(&self) -> Message {
        let id = if self.truncated {
            MessageId::LegacyPreviewCountTruncated
        } else {
            MessageId::LegacyPreviewCount
        };
        Message::with_text(id, "count", self.entry_count.to_string())
    }

    pub(super) fn types_message(&self) -> Message {
        let counts = &self.type_counts;
        let directories = counts.directories().to_string();
        let regular_files = counts.regular_files().to_string();
        let symlinks = counts.symlinks().to_string();
        let fifos = counts.fifos().to_string();
        let sockets = counts.sockets().to_string();
        let block_devices = counts.block_devices().to_string();
        let character_devices = counts.character_devices().to_string();
        let unknown = counts.unknown().to_string();
        Message::with_texts(
            MessageId::LegacyPreviewTypes,
            &[
                ("directories", directories.as_str()),
                ("regular_files", regular_files.as_str()),
                ("symlinks", symlinks.as_str()),
                ("fifos", fifos.as_str()),
                ("sockets", sockets.as_str()),
                ("block_devices", block_devices.as_str()),
                ("character_devices", character_devices.as_str()),
                ("unknown", unknown.as_str()),
            ],
        )
    }

    pub(super) fn size_message(&self) -> Message {
        match self.size_total {
            RootInventorySizeTotal::Overflow => Message::new(MessageId::LegacyPreviewSizeOverflow),
            RootInventorySizeTotal::Known(bytes) if self.truncated => Message::with_text(
                MessageId::LegacyPreviewSizePartial,
                "bytes",
                bytes.to_string(),
            ),
            RootInventorySizeTotal::Known(bytes) => {
                Message::with_text(MessageId::LegacyPreviewSize, "bytes", bytes.to_string())
            }
        }
    }
}

pub(super) fn kind_message(kind: RootInventoryEntryKind) -> Message {
    let id = match kind {
        RootInventoryEntryKind::Directory => MessageId::LegacyPreviewEntryKindDirectory,
        RootInventoryEntryKind::RegularFile => MessageId::LegacyPreviewEntryKindRegularFile,
        RootInventoryEntryKind::Symlink => MessageId::LegacyPreviewEntryKindSymlink,
        RootInventoryEntryKind::Fifo => MessageId::LegacyPreviewEntryKindFifo,
        RootInventoryEntryKind::Socket => MessageId::LegacyPreviewEntryKindSocket,
        RootInventoryEntryKind::BlockDevice => MessageId::LegacyPreviewEntryKindBlockDevice,
        RootInventoryEntryKind::CharacterDevice => MessageId::LegacyPreviewEntryKindCharacterDevice,
        RootInventoryEntryKind::Unknown => MessageId::LegacyPreviewEntryKindUnknown,
    };
    Message::new(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nekooffice_migration::{
        LegacyInventorySummary, RootInventoryEntry, RootInventoryListing, RootInventoryName,
        RootInventorySizeTotal, RootInventoryTruncation,
    };
    use std::ffi::OsString;

    fn entry(
        name: &str,
        kind: RootInventoryEntryKind,
        size_bytes: Option<u64>,
    ) -> RootInventoryEntry {
        RootInventoryEntry::new(
            RootInventoryName::new(OsString::from(name)).expect("name"),
            kind,
            size_bytes,
        )
        .expect("entry")
    }

    fn model(
        entries: Vec<RootInventoryEntry>,
        truncated: Option<RootInventoryTruncation>,
    ) -> LegacyPreviewSummaryModel {
        let listing = RootInventoryListing::new(entries, truncated).expect("listing");
        let summary = LegacyInventorySummary::from_listing(&listing).expect("summary");
        LegacyPreviewSummaryModel::from_summary(&summary)
    }

    #[test]
    fn kind_message_maps_every_storage_kind_to_its_frozen_id() {
        for (kind, id) in [
            (
                RootInventoryEntryKind::Directory,
                MessageId::LegacyPreviewEntryKindDirectory,
            ),
            (
                RootInventoryEntryKind::RegularFile,
                MessageId::LegacyPreviewEntryKindRegularFile,
            ),
            (
                RootInventoryEntryKind::Symlink,
                MessageId::LegacyPreviewEntryKindSymlink,
            ),
            (
                RootInventoryEntryKind::Fifo,
                MessageId::LegacyPreviewEntryKindFifo,
            ),
            (
                RootInventoryEntryKind::Socket,
                MessageId::LegacyPreviewEntryKindSocket,
            ),
            (
                RootInventoryEntryKind::BlockDevice,
                MessageId::LegacyPreviewEntryKindBlockDevice,
            ),
            (
                RootInventoryEntryKind::CharacterDevice,
                MessageId::LegacyPreviewEntryKindCharacterDevice,
            ),
            (
                RootInventoryEntryKind::Unknown,
                MessageId::LegacyPreviewEntryKindUnknown,
            ),
        ] {
            assert_eq!(kind_message(kind), Message::new(id));
        }
    }

    #[test]
    fn model_preserves_entries_counts_size_and_show_rules() {
        let entries = vec![
            entry("blk", RootInventoryEntryKind::BlockDevice, None),
            entry("chr", RootInventoryEntryKind::CharacterDevice, None),
            entry("dir", RootInventoryEntryKind::Directory, None),
            entry("file.txt", RootInventoryEntryKind::RegularFile, Some(10)),
            entry("link", RootInventoryEntryKind::Symlink, None),
            entry("pipe", RootInventoryEntryKind::Fifo, None),
            entry("sock", RootInventoryEntryKind::Socket, None),
            entry("unk", RootInventoryEntryKind::Unknown, None),
            entry("zfile", RootInventoryEntryKind::RegularFile, Some(5)),
        ];
        let model = model(entries, None);
        assert_eq!(model.entry_count, 9);
        assert!(!model.truncated);
        assert_eq!(model.type_counts.directories(), 1);
        assert_eq!(model.type_counts.regular_files(), 2);
        assert_eq!(model.type_counts.symlinks(), 1);
        assert_eq!(model.type_counts.fifos(), 1);
        assert_eq!(model.type_counts.sockets(), 1);
        assert_eq!(model.type_counts.block_devices(), 1);
        assert_eq!(model.type_counts.character_devices(), 1);
        assert_eq!(model.type_counts.unknown(), 1);
        assert_eq!(model.size_total, RootInventorySizeTotal::Known(15));
        assert!(!model.show_empty);
        assert!(!model.show_truncated);
        assert!(model.show_symlink_note);
        assert!(model.show_special_note);
        assert_eq!(model.entries.len(), 9);
        assert_eq!(model.entries[3].key, "3:file.txt");
        assert_eq!(model.entries[3].name, "file.txt");
        assert_eq!(model.entries[3].kind, RootInventoryEntryKind::RegularFile);
        assert_eq!(model.entries[3].size_bytes, Some(10));
        assert_eq!(
            model.entries[3].size_message(),
            Message::with_text(MessageId::LegacyPreviewEntrySize, "bytes", "10")
        );
        assert_eq!(
            model.entries[0].size_message(),
            Message::new(MessageId::LegacyPreviewEntrySizeNotShown)
        );
        assert_eq!(
            model.count_message(),
            Message::with_text(MessageId::LegacyPreviewCount, "count", "9")
        );
        assert_eq!(
            model.size_message(),
            Message::with_text(MessageId::LegacyPreviewSize, "bytes", "15")
        );
    }

    #[test]
    fn empty_and_truncated_show_rules_and_message_choices_are_exact() {
        let empty = model(Vec::new(), None);
        assert!(empty.show_empty);
        assert!(!empty.show_truncated);
        assert!(!empty.show_symlink_note);
        assert!(!empty.show_special_note);
        assert_eq!(
            empty.count_message(),
            Message::with_text(MessageId::LegacyPreviewCount, "count", "0")
        );
        assert_eq!(
            empty.size_message(),
            Message::with_text(MessageId::LegacyPreviewSize, "bytes", "0")
        );
        let truncated = model(
            vec![entry("a", RootInventoryEntryKind::RegularFile, Some(7))],
            Some(RootInventoryTruncation::EntryNameTooLong),
        );
        assert!(!truncated.show_empty);
        assert!(truncated.show_truncated);
        assert_eq!(
            truncated.count_message(),
            Message::with_text(MessageId::LegacyPreviewCountTruncated, "count", "1")
        );
        assert_eq!(
            truncated.size_message(),
            Message::with_text(MessageId::LegacyPreviewSizePartial, "bytes", "7")
        );
    }
}
