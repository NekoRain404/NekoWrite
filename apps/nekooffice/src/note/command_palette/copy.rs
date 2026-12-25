//! Structured command-palette notice and selectors-independent limits.

use nekooffice_localization::{Message, MessageId};

pub(super) const MAX_QUERY_SCALARS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaletteNotice {
    Stale,
}

impl PaletteNotice {
    pub(super) fn message(self) -> Message {
        match self {
            Self::Stale => Message::new(MessageId::NotePaletteStale),
        }
    }
}
