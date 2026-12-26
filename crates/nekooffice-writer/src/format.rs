//! Frozen writer format and input/zip limits.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocFileFormat {
    Docx,
    Odt,
}

impl DocFileFormat {
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Odt => "odt",
        }
    }

    pub fn from_leaf(name: &str) -> Option<Self> {
        if name.is_empty() || name.contains('/') || name.contains('\\') {
            return None;
        }
        let (stem, extension) = name.rsplit_once('.')?;
        if stem.is_empty() {
            return None;
        }
        if extension.eq_ignore_ascii_case("docx") {
            Some(Self::Docx)
        } else if extension.eq_ignore_ascii_case("odt") {
            Some(Self::Odt)
        } else {
            None
        }
    }

    pub fn matches_leaf(self, name: &str) -> bool {
        Self::from_leaf(name) == Some(self)
    }
}

pub const MAX_WRITER_FILE_BYTES: usize = 8_388_608;
pub const MAX_WRITER_PREVIEW_CHARS: usize = 262_144;
pub const MAX_WRITER_PREVIEW_TABS: usize = 8;
pub const MAX_WRITER_PREVIEW_SOURCE_BYTES: usize = 32 * 1024 * 1024;

pub const MAX_WRITER_ZIP_ENTRIES: u64 = 20_000;
pub const MAX_WRITER_ZIP_CENTRAL_DIRECTORY_BYTES: u64 = 8_388_608;
pub const MAX_WRITER_ZIP_NAME_BYTES: u16 = 512;
pub const MAX_WRITER_ZIP_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_WRITER_ZIP_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
