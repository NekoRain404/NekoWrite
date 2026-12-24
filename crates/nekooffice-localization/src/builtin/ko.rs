use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 1] = [PluralBranch::new(Other, "{count}개 선택됨")];

pub(super) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(SettingsTitle, "설정"),
        RawMessage::plain(ColorSchemeTitle, "색 구성표"),
        RawMessage::plain(ColorSystem, "시스템"),
        RawMessage::plain(ColorLight, "밝게"),
        RawMessage::plain(ColorDark, "어둡게"),
        RawMessage::plain(LanguageTitle, "언어"),
        RawMessage::plain(LanguageSystem, "시스템"),
        RawMessage::plain(LanguageEnglish, "English"),
        RawMessage::plain(LanguageChineseSimplified, "简体中文"),
        RawMessage::plain(LanguageChineseTraditional, "繁體中文"),
        RawMessage::plain(LanguageJapanese, "日本語"),
        RawMessage::plain(LanguageKorean, "한국어"),
        RawMessage::plain(LanguageSpanish, "Español"),
        RawMessage::plain(
            LanguageRefreshHint,
            "시스템 언어 변경 사항은 이 창으로 돌아오거나 새로 고친 후에만 적용됩니다.",
        ),
        RawMessage::plain(LanguageRefresh, "새로 고침"),
        RawMessage::plain(LanguageUnknownOption, "기타: {tag} (영어로 대체)"),
        RawMessage::plain(LanguageOtherOption, "기타: {tag}"),
        RawMessage::plain(SettingsOpen, "설정…"),
        RawMessage::plain(Retry, "저장 다시 시도"),
        RawMessage::plain(Close, "닫기"),
        RawMessage::plain(
            StatusRootUnavailable,
            "색 구성표를 변경하고 저장하려면 데이터 폴더를 승인하세요. 설정이 비활성화되었습니다.",
        ),
        RawMessage::plain(StatusLoading, "저장된 설정을 불러오는 중…"),
        RawMessage::plain(
            StatusDefault,
            "기본 색 구성표를 사용 중입니다. 변경하면 settings.json이 생성됩니다.",
        ),
        RawMessage::plain(StatusLoaded, "데이터 폴더에서 색 구성표를 불러왔습니다."),
        RawMessage::plain(StatusSavingColor, "색 구성표 저장 중…"),
        RawMessage::plain(StatusSavingLocale, "언어 저장 중…"),
        RawMessage::plain(StatusSavedColor, "색 구성표를 데이터 폴더에 저장했습니다."),
        RawMessage::plain(StatusSavedLocale, "언어를 데이터 폴더에 저장했습니다."),
        RawMessage::plain(
            StatusFailedColor,
            "색 구성표가 이 세션에 적용되었지만 저장되지 않았습니다. settings.json은 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "언어가 이 세션에 적용되었지만 저장되지 않았습니다. settings.json은 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            StatusUncertain,
            "저장 결과를 알 수 없습니다. 색 구성표는 이 세션에서만 적용됩니다. 저장된 파일은 다시 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json이 유효하지 않습니다. 파일은 변경되지 않았습니다. 이 세션에서는 시스템 색 구성표를 사용하며 설정은 읽기 전용입니다.",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json에 지원되지 않는 스키마가 있습니다. 파일은 변경되지 않았습니다. 이 세션에서는 시스템 색 구성표를 사용하며 설정은 읽기 전용입니다.",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "settings.json을 안전하게 읽을 수 없습니다. 파일은 변경되지 않았습니다. 이 세션에서는 시스템 색 구성표를 사용하며 설정은 읽기 전용입니다.",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "데이터 폴더 권한이 설정에 안전하지 않습니다. 설정이 비활성화되고 시스템 색 구성표가 사용됩니다.",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "데이터 폴더 승인이 더 이상 유효하지 않습니다. 색 구성표가 시스템으로 되돌아갔으며 설정은 읽기 전용입니다.",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "설정은 읽기 전용입니다. 이 세션에서는 모양과 언어가 시스템을 따릅니다.",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
