//! Bounded parsing for an explicitly picked LaTeX file opened as a memory
//! copy. Only picker bytes, display name and status are validated here.

use std::ffi::OsStr;

use nekooffice_localization::MessageId;
use nekooffice_migration::escape_inventory_display;
use nekooffice_tex::{MAX_SOURCE_BYTES, TexOpenError as SourceError, TexSource};
use nsh_core::file_dialog::FileFilter;
use nsh_core::picker::{FilePickRequest, PickedFile, PickedStatus};

pub(crate) const MAX_TEX_OPEN_BYTES: u64 = MAX_SOURCE_BYTES as u64;

#[derive(Debug)]
pub(crate) struct OpenedTex {
    pub(crate) title: String,
    pub(crate) source: TexSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TexOpenError {
    TooLarge,
    UnsupportedExtension,
    InvalidText,
    Unreadable,
}

impl TexOpenError {
    pub(crate) const fn message_id(self) -> MessageId {
        match self {
            Self::TooLarge => MessageId::TexOpenTooLarge,
            Self::UnsupportedExtension => MessageId::TexOpenNotTex,
            Self::InvalidText => MessageId::TexOpenInvalidText,
            Self::Unreadable => MessageId::TexOpenUnreadable,
        }
    }
}

pub(crate) fn open_tex_pick_request() -> FilePickRequest {
    FilePickRequest::new(false, 1)
        .filter(FileFilter::new("LaTeX", ["tex"]))
        .max_size(MAX_TEX_OPEN_BYTES)
}

fn last_component(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or("")
}

fn has_tex_extension(name: &str) -> bool {
    let basename = last_component(name);
    let Some((stem, extension)) = basename.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty() && extension.eq_ignore_ascii_case("tex")
}

fn classify_status(read: bool, too_large: bool) -> Result<(), TexOpenError> {
    if read {
        Ok(())
    } else if too_large {
        Err(TexOpenError::TooLarge)
    } else {
        // Future non-exhaustive statuses map to unreadable. The pinned Linux
        // picker reports read/dialog failure as an empty list (cancel).
        Err(TexOpenError::Unreadable)
    }
}

fn source_error(error: SourceError) -> TexOpenError {
    match error {
        SourceError::InvalidUtf8 { .. } | SourceError::NulUnsupported => TexOpenError::InvalidText,
        SourceError::SourceTooLarge | SourceError::ViewTooLarge => TexOpenError::TooLarge,
    }
}

fn within_limit(length: u64) -> bool {
    length <= MAX_TEX_OPEN_BYTES
}

pub(crate) fn parse_picked_tex(file: &PickedFile) -> Result<OpenedTex, TexOpenError> {
    classify_status(
        file.status == PickedStatus::Read,
        file.status == PickedStatus::TooLarge,
    )?;
    let name = last_component(&file.name);
    if !has_tex_extension(name) {
        return Err(TexOpenError::UnsupportedExtension);
    }
    let bytes = file.data.bytes();
    let bytes_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if !within_limit(file.len) || !within_limit(bytes_len) {
        return Err(TexOpenError::TooLarge);
    }
    let source = TexSource::from_bytes(bytes).map_err(source_error)?;
    let title = escape_inventory_display(OsStr::new(name));
    Ok(OpenedTex { title, source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::ImageData;

    fn picked(name: &str, bytes: &[u8]) -> PickedFile {
        PickedFile::new(name, "text/x-tex", ImageData::new(bytes.to_vec()))
    }

    #[test]
    fn request_is_one_bounded_tex_file() {
        let request = open_tex_pick_request();
        assert!(!request.multiple());
        assert!(!request.folder);
        assert_eq!(request.limit, 1);
        assert_eq!(request.max_size, Some(8_388_608));
        assert_eq!(request.filters.len(), 1);
        assert_eq!(request.filters[0].name, "LaTeX");
        assert_eq!(request.filters[0].extensions, vec!["tex"]);
    }

    #[test]
    fn extension_is_leaf_only_and_case_insensitive() {
        for name in ["a.tex", "dir/Chapter.TEX", "C:\\docs\\x.TeX"] {
            let opened = parse_picked_tex(&picked(name, b"body")).expect("valid tex");
            assert_eq!(opened.title, last_component(name));
            assert_eq!(opened.source.bytes(), b"body");
        }
        for name in [
            "README",
            "a.md",
            "a.tex.md",
            "a.tex.",
            "a.TEX.bak",
            "dir.tex/file",
        ] {
            assert!(
                matches!(
                    parse_picked_tex(&picked(name, b"body")),
                    Err(TexOpenError::UnsupportedExtension)
                ),
                "{name}"
            );
        }
    }

    #[test]
    fn status_precedes_extension_and_future_unreadable_maps_by_helper() {
        let too_large = PickedFile::too_large("file.md", "text/plain", MAX_TEX_OPEN_BYTES + 1);
        assert!(matches!(
            parse_picked_tex(&too_large),
            Err(TexOpenError::TooLarge)
        ));
        assert_eq!(classify_status(true, false), Ok(()));
        assert_eq!(classify_status(false, true), Err(TexOpenError::TooLarge));
        assert_eq!(classify_status(false, false), Err(TexOpenError::Unreadable));
        assert_eq!(
            TexOpenError::Unreadable.message_id(),
            MessageId::TexOpenUnreadable
        );
    }

    #[test]
    fn both_byte_lengths_and_tex_limits_are_enforced_atomically() {
        let exact = format!("{}aa", "文".repeat((MAX_SOURCE_BYTES as u64 / 3) as usize));
        assert_eq!(exact.len(), MAX_SOURCE_BYTES);
        let opened = parse_picked_tex(&picked("max.tex", exact.as_bytes())).expect("exact fit");
        assert_eq!(opened.source.bytes(), exact.as_bytes());

        let mut len_over = picked("len.tex", b"a");
        len_over.len = MAX_TEX_OPEN_BYTES + 1;
        assert!(matches!(
            parse_picked_tex(&len_over),
            Err(TexOpenError::TooLarge)
        ));
        let bytes_over = vec![b'a'; MAX_SOURCE_BYTES + 1];
        assert!(matches!(
            parse_picked_tex(&picked("bytes.tex", &bytes_over)),
            Err(TexOpenError::TooLarge)
        ));
        let too_many_scalars = "a".repeat(4_194_305);
        assert!(matches!(
            parse_picked_tex(&picked("scalars.tex", too_many_scalars.as_bytes())),
            Err(TexOpenError::TooLarge)
        ));
    }

    #[test]
    fn exact_bytes_bom_line_endings_unicode_and_unknown_commands_survive() {
        let raw = "\u{feff}\\unknown{文}\r\nline\rlast\nno-final".as_bytes();
        let opened = parse_picked_tex(&picked("dir/chapter.tex", raw)).expect("valid");
        assert_eq!(opened.title, "chapter.tex");
        assert_eq!(opened.source.bytes(), raw);
        assert_eq!(opened.source.view(), "\\unknown{文}\nline\nlast\nno-final");
        assert!(parse_picked_tex(&picked("empty.tex", b"")).is_ok());
        let bom_only = parse_picked_tex(&picked("bom.tex", b"\xEF\xBB\xBF")).expect("bom");
        assert_eq!(bom_only.source.bytes(), b"\xEF\xBB\xBF");
        assert_eq!(bom_only.source.view(), "");
    }

    #[test]
    fn invalid_utf8_and_nul_are_rejected_without_replacement() {
        for bytes in [b"\xFF\xFE".as_slice(), b"a\0b".as_slice()] {
            assert!(matches!(
                parse_picked_tex(&picked("bad.tex", bytes)),
                Err(TexOpenError::InvalidText)
            ));
        }
    }

    #[test]
    fn title_uses_escaped_leaf_and_hides_directories() {
        let opened = parse_picked_tex(&picked("dir/bad\u{202E}name.tex", b"x")).expect("valid");
        assert_eq!(opened.title, "bad\\u{202E}name.tex");
        assert!(!opened.title.contains("dir/"));
    }
}
