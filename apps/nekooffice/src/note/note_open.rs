//! Bounded parsing for an explicitly picked Markdown file opened as an
//! in-memory copy. No path, filesystem or YAML/Markdown interpretation lives
//! here: only the picker's bytes, name and status are validated.

use std::ffi::OsStr;

use nekooffice_migration::escape_inventory_display;
use nekooffice_platform::SelectedFileTarget;
use nsh_core::file_dialog::FileFilter;
use nsh_core::picker::{FilePickRequest, PickedFile, PickedStatus};

use super::NoteKind;

pub(crate) const MAX_OPEN_BYTES: u64 = 8_388_608;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpenedNote {
    pub(crate) kind: NoteKind,
    pub(crate) title: String,
    pub(crate) raw_title: String,
    pub(crate) source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenError {
    TooLarge,
    UnsupportedExtension,
    InvalidText,
    Unreadable,
    StatusChanged,
    TicketExhausted,
    SequenceExhausted,
    InputPending,
}

impl OpenError {
    pub(crate) const fn message(self) -> &'static str {
        match self {
            Self::TooLarge => {
                "The selected file is larger than the 8 MiB memory-only limit; no tab was opened."
            }
            Self::UnsupportedExtension => {
                "The selected file is not a .md or .mdx file; no tab was opened."
            }
            Self::InvalidText => "The selected file is not valid UTF-8 text; no tab was opened.",
            Self::Unreadable => "The selected file could not be read; no tab was opened.",
            Self::StatusChanged => {
                "The file was not opened because the window state changed; no tab was added."
            }
            Self::TicketExhausted => {
                "Could not start the file selection because the in-memory ticket is exhausted; no tab was opened."
            }
            Self::SequenceExhausted => {
                "Could not open a new memory tab: the in-memory document sequence is exhausted."
            }
            Self::InputPending => {
                "Finish (Enter) or cancel (Esc) the input method composition first."
            }
        }
    }
}

pub(crate) fn open_pick_request() -> FilePickRequest {
    FilePickRequest::new(false, 1)
        .filter(FileFilter::new("Markdown", ["md", "mdx"]))
        .max_size(MAX_OPEN_BYTES)
}

fn last_component(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or("")
}

fn kind_from_name(name: &str) -> Result<NoteKind, OpenError> {
    let basename = last_component(name);
    let Some(dot) = basename.rfind('.') else {
        return Err(OpenError::UnsupportedExtension);
    };
    let extension = &basename[dot + 1..];
    if extension.eq_ignore_ascii_case("md") {
        Ok(NoteKind::Md)
    } else if extension.eq_ignore_ascii_case("mdx") {
        Ok(NoteKind::Mdx)
    } else {
        Err(OpenError::UnsupportedExtension)
    }
}

fn classify_status(read: bool, too_large: bool) -> Result<(), OpenError> {
    if read {
        Ok(())
    } else if too_large {
        Err(OpenError::TooLarge)
    } else {
        // Defensive wildcard for pinned PickedStatus's non-exhaustive enum.
        Err(OpenError::Unreadable)
    }
}

fn decode_markdown_source(bytes: &[u8]) -> Result<String, OpenError> {
    let source = std::str::from_utf8(bytes).map_err(|_| OpenError::InvalidText)?;
    if source.contains('\0') {
        return Err(OpenError::InvalidText);
    }
    Ok(source.to_owned())
}

fn within_open_limit(bytes: &[u8]) -> bool {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX) <= MAX_OPEN_BYTES
}

pub(crate) fn parse_disk_markdown(
    target: &SelectedFileTarget,
    bytes: &[u8],
) -> Result<OpenedNote, OpenError> {
    let kind = kind_from_name(target.leaf_str())?;
    if !within_open_limit(bytes) {
        return Err(OpenError::TooLarge);
    }
    let source = decode_markdown_source(bytes)?;
    let raw_title = target.leaf_str().to_owned();
    let title = escape_inventory_display(OsStr::new(&raw_title));
    Ok(OpenedNote {
        kind,
        title,
        raw_title,
        source,
    })
}

pub(crate) fn parse_picked_file(file: &PickedFile) -> Result<OpenedNote, OpenError> {
    classify_status(
        file.status == PickedStatus::Read,
        file.status == PickedStatus::TooLarge,
    )?;
    let kind = kind_from_name(&file.name)?;
    let bytes = file.data.bytes();
    let bytes_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if file.len > MAX_OPEN_BYTES || bytes_len > MAX_OPEN_BYTES {
        return Err(OpenError::TooLarge);
    }
    let source = decode_markdown_source(bytes)?;
    let raw_title = last_component(&file.name).to_owned();
    let title = escape_inventory_display(OsStr::new(&raw_title));
    Ok(OpenedNote {
        kind,
        title,
        raw_title,
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::ImageData;
    use std::ffi::OsStr;

    fn picked(name: &str, bytes: &[u8]) -> PickedFile {
        PickedFile::new(name, "text/markdown", ImageData::new(bytes.to_vec()))
    }

    #[test]
    fn accepts_md_and_mdx_with_ascii_case_insensitive_extensions() {
        for (name, kind, title) in [
            ("note.md", NoteKind::Md, "note.md"),
            ("dir/sub/Note.MD", NoteKind::Md, "Note.MD"),
            ("C:\\docs\\Chapter.MdX", NoteKind::Mdx, "Chapter.MdX"),
        ] {
            let parsed = parse_picked_file(&picked(name, b"body")).expect("valid markdown");
            assert_eq!(parsed.kind, kind, "{name}");
            assert_eq!(parsed.title, title, "{name}");
            assert_eq!(parsed.source, "body");
        }
    }

    #[test]
    fn rejects_missing_and_other_extensions_including_multi_dot_names() {
        for name in ["README", "notes.txt", "file.md.txt", "file.md.", "dir/file"] {
            assert_eq!(
                parse_picked_file(&picked(name, b"body")),
                Err(OpenError::UnsupportedExtension),
                "{name}"
            );
        }
    }

    #[test]
    fn status_precedes_extension_and_unreadable_is_mapped_by_helper() {
        let too_large = PickedFile::too_large("file.txt", "text/plain", MAX_OPEN_BYTES + 1);
        assert_eq!(
            parse_picked_file(&too_large),
            Err(OpenError::TooLarge),
            "TooLarge status is checked before the extension"
        );
        assert_eq!(classify_status(true, false), Ok(()));
        assert_eq!(classify_status(false, true), Err(OpenError::TooLarge));
        assert_eq!(classify_status(false, false), Err(OpenError::Unreadable));
    }

    #[test]
    fn size_limit_accepts_exact_boundary_and_rejects_both_len_and_bytes_over() {
        let exact = vec![b'a'; MAX_OPEN_BYTES as usize];
        let parsed = parse_picked_file(&picked("max.md", &exact)).expect("exact limit accepted");
        assert_eq!(parsed.source.len(), MAX_OPEN_BYTES as usize);

        let mut len_over = picked("len.md", b"a");
        len_over.len = MAX_OPEN_BYTES + 1;
        assert_eq!(parse_picked_file(&len_over), Err(OpenError::TooLarge));

        let mut bytes_over = vec![b'a'; MAX_OPEN_BYTES as usize + 1];
        assert_eq!(
            parse_picked_file(&picked("bytes.md", &bytes_over)),
            Err(OpenError::TooLarge)
        );
        bytes_over.clear();

        let mut bad_extension_over = picked("big.txt", b"a");
        bad_extension_over.len = MAX_OPEN_BYTES + 1;
        assert_eq!(
            parse_picked_file(&bad_extension_over),
            Err(OpenError::UnsupportedExtension),
            "extension is checked before size"
        );
    }

    #[test]
    fn legacy_priority_extension_before_sizes_and_sizes_before_text_decode() {
        let bytes_over = vec![b'a'; MAX_OPEN_BYTES as usize + 1];
        assert_eq!(
            parse_picked_file(&picked("big.txt", &bytes_over)),
            Err(OpenError::UnsupportedExtension),
            "real bytes over the limit with a bad extension still reports extension"
        );
        let mut len_over_bad_utf8 = picked("bad.md", b"\xFF\xFE");
        len_over_bad_utf8.len = MAX_OPEN_BYTES + 1;
        assert_eq!(
            parse_picked_file(&len_over_bad_utf8),
            Err(OpenError::TooLarge),
            "declared len over the limit precedes UTF-8 validation"
        );
        let mut len_over_nul = picked("nul.md", b"a\0b");
        len_over_nul.len = MAX_OPEN_BYTES + 1;
        assert_eq!(
            parse_picked_file(&len_over_nul),
            Err(OpenError::TooLarge),
            "declared len over the limit precedes NUL validation"
        );
    }

    #[test]
    fn empty_is_valid_but_invalid_utf8_and_nul_are_invalid_text() {
        let empty = parse_picked_file(&picked("empty.md", b"")).expect("empty file is valid");
        assert_eq!(empty.source, "");
        assert_eq!(empty.kind, NoteKind::Md);

        assert_eq!(
            parse_picked_file(&picked("bad.md", b"\xFF\xFE")),
            Err(OpenError::InvalidText)
        );
        assert_eq!(
            parse_picked_file(&picked("nul.md", b"a\0b")),
            Err(OpenError::InvalidText)
        );
    }

    #[test]
    fn source_bytes_keep_bom_crlf_and_frontmatter_for_note_source() {
        let raw = "\u{feff}---\r\ntitle: x\r\n---\r\n\r\nbody\r\n";
        let parsed = parse_picked_file(&picked("copy.mdx", raw.as_bytes())).expect("valid");
        assert_eq!(parsed.kind, NoteKind::Mdx);
        assert_eq!(parsed.source, raw);
        let note = nekooffice_note::NoteSource::from_source(&parsed.source);
        assert_eq!(note.body(), "body\r\n");
        assert_eq!(note.assembled(), raw);
    }

    #[test]
    fn title_strips_directories_and_escapes_exactly_once() {
        let raw_name = "dir/bad\u{202E}\u{0001}name.md";
        let parsed = parse_picked_file(&picked(raw_name, b"body")).expect("valid");
        let expected = escape_inventory_display(OsStr::new("bad\u{202E}\u{0001}name.md"));
        assert_eq!(parsed.title, expected);
        assert_eq!(parsed.raw_title, "bad\u{202E}\u{0001}name.md");
        assert_eq!(parsed.title, "bad\\u{202E}\\x01name.md");
        assert!(
            !parsed.title.contains("\\\\u"),
            "must not re-escape the escaper output"
        );

        let long = format!("{}.md", "a".repeat(200));
        let parsed = parse_picked_file(&picked(&long, b"body")).expect("long name");
        assert_eq!(parsed.title, long);
        assert_eq!(parsed.raw_title, long);
        let backslash = parse_picked_file(&picked("dir\\sub\\side.md", b"body")).expect("path");
        assert_eq!(backslash.raw_title, "side.md");
        assert_eq!(backslash.title, "side.md");
    }

    #[test]
    fn every_open_error_message_is_exact() {
        for (error, expected) in [
            (
                OpenError::TooLarge,
                "The selected file is larger than the 8 MiB memory-only limit; no tab was opened.",
            ),
            (
                OpenError::UnsupportedExtension,
                "The selected file is not a .md or .mdx file; no tab was opened.",
            ),
            (
                OpenError::InvalidText,
                "The selected file is not valid UTF-8 text; no tab was opened.",
            ),
            (
                OpenError::Unreadable,
                "The selected file could not be read; no tab was opened.",
            ),
            (
                OpenError::StatusChanged,
                "The file was not opened because the window state changed; no tab was added.",
            ),
            (
                OpenError::TicketExhausted,
                "Could not start the file selection because the in-memory ticket is exhausted; no tab was opened.",
            ),
            (
                OpenError::SequenceExhausted,
                "Could not open a new memory tab: the in-memory document sequence is exhausted.",
            ),
            (
                OpenError::InputPending,
                "Finish (Enter) or cancel (Esc) the input method composition first.",
            ),
        ] {
            assert_eq!(error.message(), expected);
        }
    }

    #[test]
    fn pick_request_is_single_markdown_bounded_to_eight_mib() {
        let request = open_pick_request();
        assert_eq!(request.limit, 1);
        assert!(!request.multiple());
        assert!(!request.folder);
        assert_eq!(request.max_size, Some(MAX_OPEN_BYTES));
        assert_eq!(request.size_limit(), MAX_OPEN_BYTES);
        assert_eq!(request.filters.len(), 1);
        assert_eq!(request.filters[0].name, "Markdown");
        assert_eq!(request.filters[0].extensions, vec!["md", "mdx"]);
    }
}
