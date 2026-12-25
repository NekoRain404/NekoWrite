use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const SEARCH_COUNT: [PluralBranch; 1] = [PluralBranch::new(Other, "{count} 个匹配")];

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSearchLabel, "搜索已打开的 Markdown 标签页"),
        RawMessage::plain(NoteSearchPlaceholder, "搜索已打开的 Markdown 标签页"),
        RawMessage::plain(NoteSearchClear, "清除"),
        RawMessage::plain(NoteSearchNoTabs, "没有打开的 Markdown 标签页。"),
        RawMessage::plain(
            NoteSearchEmptyQuery,
            "输入内容以搜索已打开的 Markdown 标签页。",
        ),
        RawMessage::plain(
            NoteSearchNoResults,
            "已打开的 Markdown 标签页中没有匹配项。",
        ),
        RawMessage::plural(NoteSearchCount, &SEARCH_COUNT),
        RawMessage::plain(
            NoteSearchTruncated,
            "共 {total} 个匹配，仅显示前 {limit} 个。",
        ),
        RawMessage::plain(NoteSearchPositionTitle, "标题"),
        RawMessage::plain(NoteSearchPositionLine, "第 {line} 行"),
        RawMessage::plain(
            NoteSearchResultAccessible,
            "#{display} {title}；{position}；{snippet}",
        ),
        RawMessage::plain(NotePaletteLabel, "命令面板"),
        RawMessage::plain(NotePaletteInputLabel, "输入命令"),
        RawMessage::plain(NotePalettePlaceholder, "输入命令"),
        RawMessage::plain(NotePaletteNoCommands, "当前没有可用的命令。"),
        RawMessage::plain(NotePaletteNoMatches, "没有匹配的命令。"),
        RawMessage::plain(NotePaletteStale, "该命令当前不可用。"),
        RawMessage::plain(NoteCommandNewMd, "新建 Markdown（.md）"),
        RawMessage::plain(NoteCommandSave, "保存"),
        RawMessage::plain(NoteCommandCloseTab, "关闭标签页"),
        RawMessage::plain(NoteCommandSearchTabs, "搜索已打开的 Markdown 标签页"),
    ]
}
