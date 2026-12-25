use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const SEARCH_COUNT: [PluralBranch; 1] = [PluralBranch::new(Other, "{count} 件の一致")];

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSearchLabel, "開いている Markdown タブを検索"),
        RawMessage::plain(NoteSearchPlaceholder, "開いている Markdown タブを検索"),
        RawMessage::plain(NoteSearchClear, "クリア"),
        RawMessage::plain(NoteSearchNoTabs, "開いている Markdown タブはありません。"),
        RawMessage::plain(
            NoteSearchEmptyQuery,
            "入力して開いている Markdown タブを検索します。",
        ),
        RawMessage::plain(
            NoteSearchNoResults,
            "開いている Markdown タブに一致する項目はありません。",
        ),
        RawMessage::plural(NoteSearchCount, &SEARCH_COUNT),
        RawMessage::plain(
            NoteSearchTruncated,
            "一致する {total} 件のうち、最初の {limit} 件を表示しています。",
        ),
        RawMessage::plain(NoteSearchPositionTitle, "タイトル"),
        RawMessage::plain(NoteSearchPositionLine, "{line} 行目"),
        RawMessage::plain(
            NoteSearchResultAccessible,
            "#{display} {title}；{position}；{snippet}",
        ),
        RawMessage::plain(NotePaletteLabel, "コマンドパレット"),
        RawMessage::plain(NotePaletteInputLabel, "コマンドを入力"),
        RawMessage::plain(NotePalettePlaceholder, "コマンドを入力"),
        RawMessage::plain(
            NotePaletteNoCommands,
            "現在使用できるコマンドはありません。",
        ),
        RawMessage::plain(NotePaletteNoMatches, "一致するコマンドはありません。"),
        RawMessage::plain(NotePaletteStale, "そのコマンドは現在使用できません。"),
        RawMessage::plain(NoteCommandNewMd, "新しい Markdown（.md）"),
        RawMessage::plain(NoteCommandSave, "保存"),
        RawMessage::plain(NoteCommandCloseTab, "タブを閉じる"),
        RawMessage::plain(NoteCommandSearchTabs, "開いている Markdown タブを検索"),
    ]
}
