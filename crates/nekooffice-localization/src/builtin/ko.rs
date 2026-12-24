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
            "모양 설정을 변경하고 저장하려면 데이터 폴더를 승인하세요. 설정이 비활성화되었습니다.",
        ),
        RawMessage::plain(StatusLoading, "저장된 설정을 불러오는 중…"),
        RawMessage::plain(
            StatusDefault,
            "기본 모양 설정을 사용하고 있습니다. 변경하면 settings.json이 생성됩니다.",
        ),
        RawMessage::plain(StatusLoaded, "데이터 폴더에서 모양 설정을 불러왔습니다."),
        RawMessage::plain(StatusSavingColor, "모양 설정을 저장하는 중…"),
        RawMessage::plain(StatusSavingLocale, "언어 저장 중…"),
        RawMessage::plain(StatusSavedColor, "모양 설정을 데이터 폴더에 저장했습니다."),
        RawMessage::plain(StatusSavedLocale, "언어를 데이터 폴더에 저장했습니다."),
        RawMessage::plain(
            StatusFailedColor,
            "모양이 이 세션에 적용되었지만 저장되지 않았습니다. 이 쓰기는 settings.json을 변경하지 않았습니다.",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "언어가 이 세션에 적용되었지만 저장되지 않았습니다. settings.json은 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            StatusUncertain,
            "저장 결과가 불확실합니다. 모양 설정은 이 세션에서만 적용됩니다. 저장된 파일은 다시 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json이(가) 잘못되었습니다. 파일은 변경되지 않았습니다. 이 세션에서는 기본 제공 모양과 시스템 동작 규칙을 사용하며 설정은 읽기 전용입니다.",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json이(가) 지원되지 않는 스키마를 사용합니다. 파일은 변경되지 않았습니다. 이 세션에서는 기본 제공 모양과 시스템 동작 규칙을 사용하며 설정은 읽기 전용입니다.",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "settings.json을(를) 안전하게 읽을 수 없습니다. 파일은 변경되지 않았습니다. 이 세션에서는 기본 제공 모양과 시스템 동작 규칙을 사용하며 설정은 읽기 전용입니다.",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "데이터 폴더 권한이 설정에 안전하지 않습니다. 설정이 비활성화되었으며 기본 제공 모양과 시스템 동작 규칙이 사용됩니다.",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "데이터 폴더 승인이 더 이상 최신이 아닙니다. 이 세션에서 기본 제공 모양과 시스템 동작 규칙이 복원되었으며 설정은 읽기 전용입니다.",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "설정은 읽기 전용입니다. 이 세션에서는 기본 제공 모양과 시스템 동작 규칙이 사용됩니다.",
        ),
        RawMessage::plain(ThemeTitle, "테마"),
        RawMessage::plain(ThemeBuiltin, "기본 제공"),
        RawMessage::plain(ReducedMotionTitle, "동작 줄이기"),
        RawMessage::plain(ReducedMotionOnSystem, "켬(시스템)"),
        RawMessage::plain(ReducedMotionOffSystem, "끔(시스템)"),
        RawMessage::plain(ReducedMotionUnavailable, "켬 — 시스템 설정을 읽을 수 없음"),
        RawMessage::plain(ReducedMotionLoading, "시스템 동작 설정을 읽는 중…"),
        RawMessage::plain(
            ThemeUnavailableWarning,
            "저장된 테마 \"{id}\"을(를) 사용할 수 없습니다. 기본 제공 테마를 사용합니다. 테마를 선택할 때까지 유지됩니다.",
        ),
        RawMessage::plain(
            SystemColorUnknownInitialWarning,
            "시스템 색상 구성을 사용할 수 없습니다. 이 세션에서는 밝게 표시합니다.",
        ),
        RawMessage::plain(
            SystemColorUnknownKeepingLastWarning,
            "시스템 색상 구성을 읽을 수 없습니다. 다시 읽을 수 있을 때까지 마지막으로 알려진 색상 구성을 유지합니다.",
        ),
        RawMessage::plain(
            MotionUnknownWarning,
            "시스템 동작 줄이기 설정을 읽을 수 없습니다. 동작이 비활성화되었습니다.",
        ),
        RawMessage::plain(
            SubscriptionUnavailableWarning,
            "시스템 변경 사항은 이 창이 다시 포커스를 받아야 반영될 수 있습니다.",
        ),
        RawMessage::plain(
            TokenFallbackWarning,
            "일부 테마 색상이 없습니다. 안전한 대체 색상을 사용하고 있습니다.",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
