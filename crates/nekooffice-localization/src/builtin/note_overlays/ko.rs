use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const SEARCH_COUNT: [PluralBranch; 1] = [PluralBranch::new(Other, "{count}개 일치")];

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSearchLabel, "열린 Markdown 탭 검색"),
        RawMessage::plain(NoteSearchPlaceholder, "열린 Markdown 탭 검색"),
        RawMessage::plain(NoteSearchClear, "지우기"),
        RawMessage::plain(NoteSearchNoTabs, "열린 Markdown 탭이 없습니다."),
        RawMessage::plain(
            NoteSearchEmptyQuery,
            "입력하여 열린 Markdown 탭을 검색하세요.",
        ),
        RawMessage::plain(
            NoteSearchNoResults,
            "열린 Markdown 탭에서 일치하는 항목이 없습니다.",
        ),
        RawMessage::plural(NoteSearchCount, &SEARCH_COUNT),
        RawMessage::plain(
            NoteSearchTruncated,
            "일치하는 항목 {total}개 중 처음 {limit}개만 표시합니다.",
        ),
        RawMessage::plain(NoteSearchPositionTitle, "제목"),
        RawMessage::plain(NoteSearchPositionLine, "{line}번째 줄"),
        RawMessage::plain(
            NoteSearchResultAccessible,
            "#{display} {title}; {position}; {snippet}",
        ),
        RawMessage::plain(NotePaletteLabel, "명령 팔레트"),
        RawMessage::plain(NotePaletteInputLabel, "명령 입력"),
        RawMessage::plain(NotePalettePlaceholder, "명령 입력"),
        RawMessage::plain(
            NotePaletteNoCommands,
            "지금 사용할 수 있는 명령이 없습니다.",
        ),
        RawMessage::plain(NotePaletteNoMatches, "일치하는 명령이 없습니다."),
        RawMessage::plain(NotePaletteStale, "해당 명령은 지금 사용할 수 없습니다."),
        RawMessage::plain(NoteCommandNewMd, "새 Markdown(.md)"),
        RawMessage::plain(NoteCommandSave, "저장"),
        RawMessage::plain(NoteCommandCloseTab, "탭 닫기"),
        RawMessage::plain(NoteCommandSearchTabs, "열린 Markdown 탭 검색"),
    ]
}
