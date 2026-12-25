use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const SEARCH_COUNT: [PluralBranch; 1] = [PluralBranch::new(Other, "{count} 個符合")];

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSearchLabel, "搜尋已開啟的 Markdown 分頁"),
        RawMessage::plain(NoteSearchPlaceholder, "搜尋已開啟的 Markdown 分頁"),
        RawMessage::plain(NoteSearchClear, "清除"),
        RawMessage::plain(NoteSearchNoTabs, "沒有開啟的 Markdown 分頁。"),
        RawMessage::plain(
            NoteSearchEmptyQuery,
            "輸入內容以搜尋已開啟的 Markdown 分頁。",
        ),
        RawMessage::plain(
            NoteSearchNoResults,
            "已開啟的 Markdown 分頁中沒有符合項目。",
        ),
        RawMessage::plural(NoteSearchCount, &SEARCH_COUNT),
        RawMessage::plain(
            NoteSearchTruncated,
            "共 {total} 個符合，僅顯示前 {limit} 個。",
        ),
        RawMessage::plain(NoteSearchPositionTitle, "標題"),
        RawMessage::plain(NoteSearchPositionLine, "第 {line} 行"),
        RawMessage::plain(
            NoteSearchResultAccessible,
            "#{display} {title}；{position}；{snippet}",
        ),
        RawMessage::plain(NotePaletteLabel, "命令面板"),
        RawMessage::plain(NotePaletteInputLabel, "輸入命令"),
        RawMessage::plain(NotePalettePlaceholder, "輸入命令"),
        RawMessage::plain(NotePaletteNoCommands, "目前沒有可用的命令。"),
        RawMessage::plain(NotePaletteNoMatches, "沒有符合的命令。"),
        RawMessage::plain(NotePaletteStale, "該命令目前無法使用。"),
        RawMessage::plain(NoteCommandNewMd, "新建 Markdown（.md）"),
        RawMessage::plain(NoteCommandSave, "儲存"),
        RawMessage::plain(NoteCommandCloseTab, "關閉分頁"),
        RawMessage::plain(NoteCommandSearchTabs, "搜尋已開啟的 Markdown 分頁"),
    ]
}
