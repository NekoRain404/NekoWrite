use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const SEARCH_COUNT: [PluralBranch; 2] = [
    PluralBranch::new(One, "{count} match"),
    PluralBranch::new(Other, "{count} matches"),
];

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSearchLabel, "Search open Markdown tabs"),
        RawMessage::plain(NoteSearchPlaceholder, "Search open Markdown tabs"),
        RawMessage::plain(NoteSearchClear, "Clear"),
        RawMessage::plain(NoteSearchNoTabs, "No Markdown tabs are open."),
        RawMessage::plain(NoteSearchEmptyQuery, "Type to search open Markdown tabs."),
        RawMessage::plain(NoteSearchNoResults, "No matches in open Markdown tabs."),
        RawMessage::plural(NoteSearchCount, &SEARCH_COUNT),
        RawMessage::plain(
            NoteSearchTruncated,
            "Showing first {limit} of {total} matches.",
        ),
        RawMessage::plain(NoteSearchPositionTitle, "Title"),
        RawMessage::plain(NoteSearchPositionLine, "Line {line}"),
        RawMessage::plain(
            NoteSearchResultAccessible,
            "#{display} {title}; {position}; {snippet}",
        ),
        RawMessage::plain(NotePaletteLabel, "Command palette"),
        RawMessage::plain(NotePaletteInputLabel, "Type a command"),
        RawMessage::plain(NotePalettePlaceholder, "Type a command"),
        RawMessage::plain(
            NotePaletteNoCommands,
            "No commands are available right now.",
        ),
        RawMessage::plain(NotePaletteNoMatches, "No matching commands."),
        RawMessage::plain(NotePaletteStale, "That command is not available now."),
        RawMessage::plain(NoteCommandNewMd, "New Markdown (.md)"),
        RawMessage::plain(NoteCommandSave, "Save"),
        RawMessage::plain(NoteCommandCloseTab, "Close tab"),
        RawMessage::plain(NoteCommandSearchTabs, "Search open Markdown tabs"),
    ]
}
