use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 1] = [PluralBranch::new(Other, "{count}개 선택됨")];

pub(super) fn entries() -> Vec<RawMessage> {
    let mut entries = vec![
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
        RawMessage::plain(TrashOpen, "휴지통…"),
        RawMessage::plain(TrashPanelTitle, "휴지통"),
        RawMessage::plain(TrashMoveOpen, "휴지통으로 이동…"),
        RawMessage::plain(TrashMoveConfirm, "휴지통으로 이동"),
        RawMessage::plain(TrashCancel, "취소"),
        RawMessage::plain(TrashSaveAndMove, "저장 후 이동"),
        RawMessage::plain(TrashDiscardAndMove, "버리고 이동"),
        RawMessage::plain(
            TrashSaveFailed,
            "저장하지 못했습니다. 문서가 이동되지 않았습니다.",
        ),
        RawMessage::plain(TrashMoving, "휴지통으로 이동 중…"),
        RawMessage::plain(
            TrashSourceChanged,
            "이 파일이 디스크에서 변경되었습니다. 아무것도 이동되지 않았습니다. 확인한 후 다시 시도하세요.",
        ),
        RawMessage::plain(
            TrashRestoreUnavailable,
            "이 문서가 포함된 보관함을 열어 복원하세요.",
        ),
        RawMessage::plain(TrashDeleteDescription, "이 작업은 되돌릴 수 없습니다."),
        RawMessage::plain(TrashDeleteConfirm, "영구 삭제"),
        RawMessage::plain(TrashEmptyTitle, "휴지통이 비어 있습니다"),
        RawMessage::plain(
            TrashEmptyDescription,
            "삭제된 문서는 영구 삭제할 때까지 여기에 남아 있습니다.",
        ),
        RawMessage::plain(TrashNeedsAttentionGeneric, "주의 필요"),
        RawMessage::plain(TrashRestoreLabel, "복원"),
        RawMessage::plain(TrashLoading, "휴지통 불러오는 중…"),
        RawMessage::plain(TrashConfirmScope, "이 데이터 폴더"),
        RawMessage::plain(
            TrashMoveUnavailableOutsideRoot,
            "승인된 데이터 폴더 밖의 파일은 휴지통으로 이동할 수 없습니다.",
        ),
        RawMessage::plain(
            TrashMoveFailedNothingChanged,
            "문서를 휴지통으로 이동하지 못했습니다. 아무것도 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            TrashMoveRootChanged,
            "승인된 데이터 폴더가 변경되었습니다. 아무것도 이동되지 않았습니다.",
        ),
        RawMessage::plain(
            TrashRestoreFailed,
            "이 문서를 복원하지 못했습니다. 아무것도 덮어쓰지 않았습니다.",
        ),
        RawMessage::plain(TrashListFailed, "휴지통을 불러오지 못했습니다."),
        RawMessage::plain(
            TrashMoveNeedsAttention,
            "주의 필요: 이동을 완료하려면 복구가 필요합니다.",
        ),
        RawMessage::plain(
            TrashRestoreNeedsAttention,
            "주의 필요: 복원을 완료하려면 복구가 필요합니다.",
        ),
        RawMessage::plain(
            TrashDeleteNeedsAttention,
            "주의 필요: 삭제를 완료하려면 복구가 필요합니다.",
        ),
        RawMessage::plain(
            TrashBusy,
            "휴지통 작업이 아직 끝나지 않았습니다. 다시 시도하세요.",
        ),
        RawMessage::plain(
            TrashChangedBeforeMove,
            "이 문서가 이동 전에 변경되었습니다. 아무것도 이동되지 않았습니다.",
        ),
        RawMessage::plain(TrashMovedNotice, "문서를 휴지통으로 이동했습니다."),
        RawMessage::plain(
            TrashTabKept,
            "이동 중에 문서가 변경되었습니다. 탭은 열린 상태로 유지됩니다.",
        ),
        RawMessage::plain(
            TrashDeleteFailedGeneric,
            "이 문서를 삭제하지 못했습니다. 아직 휴지통에 있습니다.",
        ),
        RawMessage::plain(TrashUnreadableEntryName, "[읽을 수 없는 휴지통 항목]"),
        RawMessage::plain(TrashCheckingRestore, "문서가 복원되었는지 확인 중…"),
        RawMessage::plain(
            TrashMoveConfirmTitle,
            "“{name}”을(를) 휴지통으로 이동할까요?",
        ),
        RawMessage::plain(
            TrashDirtyTitle,
            "“{name}”을(를) 휴지통으로 이동하기 전에 변경 사항을 저장할까요?",
        ),
        RawMessage::plain(TrashCheckingTitle, "“{name}”이(가) 이동되었는지 확인 중…"),
        RawMessage::plain(
            TrashRestoreOccupied,
            "원래 위치가 사용 중이어서 “{name}”을(를) 복원할 수 없습니다. 아무것도 덮어쓰지 않았습니다.",
        ),
        RawMessage::plain(TrashDeleteTitle, "“{name}”을(를) 영구 삭제할까요?"),
        RawMessage::plain(
            TrashDeleteFailed,
            "“{name}”을(를) 삭제하지 못했습니다. 아직 휴지통에 있습니다.",
        ),
        RawMessage::plain(TrashDeleteSuccess, "“{name}”을(를) 영구 삭제했습니다."),
        RawMessage::plain(
            TrashRestoreSuccess,
            "“{name}”을(를) 원래 위치로 복원했습니다.",
        ),
        RawMessage::plain(TrashQuarantine, "격리: {name}"),
        RawMessage::plain(
            TrashMoveConfirmDescription,
            "{vault}에서 나가며 영구 삭제할 때까지 복원 가능한 상태로 남습니다.",
        ),
        RawMessage::plain(TrashNeedsAttentionReason, "주의 필요: {reason}"),
        RawMessage::plain(TrashRowBytes, "{size}바이트"),
        RawMessage::plain(TrashRowDeletedAt, "삭제 시각: {time}"),
        RawMessage::plain(FontsTitle, "글꼴"),
        RawMessage::plain(FontSourceTitle, "글꼴 소스"),
        RawMessage::plain(FontSourceBundled, "번들"),
        RawMessage::plain(FontSourceSystem, "시스템"),
        RawMessage::plain(FontCjkTitle, "기본 CJK 글꼴군"),
        RawMessage::plain(FontLocaleDefault, "로캘 기본값"),
        RawMessage::plain(FontUiRole, "인터페이스 글꼴(미리 보기만)"),
        RawMessage::plain(FontSourceRole, "소스 텍스트 글꼴(미리 보기만)"),
        RawMessage::plain(FontEditorRole, "렌더링 노트 글꼴(미리 보기만)"),
        RawMessage::plain(FontFollowViewDefault, "뷰 기본값 따르기"),
        RawMessage::plain(FontDefaultOption, "기본"),
        RawMessage::plain(
            FontPreviewOnly,
            "미리 보기만 — 이 설정은 아직 앱 뷰를 바꾸지 않습니다.",
        ),
        RawMessage::plain(
            FontBundledNotPackaged,
            "이 빌드에는 번들 Noto CJK 글꼴이 포함되어 있지 않습니다.",
        ),
        RawMessage::plain(
            FontBundledCatalogInvalid,
            "번들 글꼴 목록이 잘못되어 설치되지 않았습니다.",
        ),
        RawMessage::plain(FontMonospaced, "고정폭"),
        RawMessage::plain(FontProportional, "가변폭"),
        RawMessage::plain(FontUnknown, "알 수 없음"),
        RawMessage::plain(FontUnverified, "검증 안 됨"),
        RawMessage::plain(FontRefresh, "새로 고침"),
        RawMessage::plain(FontRetry, "다시 시도"),
        RawMessage::plain(FontLoadingSystem, "시스템 글꼴 불러오는 중…"),
        RawMessage::plain(FontLoadingBundled, "번들 글꼴 목록 불러오는 중…"),
        RawMessage::plain(
            FontSystemNotLoaded,
            "시스템 글꼴을 아직 불러오지 않았습니다.",
        ),
        RawMessage::plain(FontCheckingFamily, "“{family}” 사용 가능 여부 확인 중…"),
        RawMessage::plain(FontVerifyFailed, "시스템 글꼴을 확인할 수 없었습니다."),
        RawMessage::plain(FontScanFailed, "시스템 글꼴을 읽을 수 없었습니다."),
        RawMessage::plain(
            FontScanFailedKeeping,
            "시스템 글꼴을 읽을 수 없어 마지막으로 확인한 목록을 유지합니다.",
        ),
        RawMessage::plain(FontNoSystemFonts, "시스템 글꼴을 찾지 못했습니다."),
        RawMessage::plain(
            FontPreviewUnavailable,
            "이 플랫폼에서는 글꼴 미리 보기를 사용할 수 없습니다.",
        ),
        RawMessage::plain(FontCjkAppliedFamily, "기본 CJK 글꼴군: {family}"),
        RawMessage::plain(FontCjkAppliedPlatform, "기본 CJK 글꼴군: 플랫폼 기본값"),
        RawMessage::plain(FontUsingSelected, "선택한 글꼴 “{family}” 사용 중."),
        RawMessage::plain(FontUsingDefault, "기본 글꼴 “{family}” 사용 중."),
        RawMessage::plain(FontUsingPlatform, "플랫폼 기본 글꼴 사용 중."),
        RawMessage::plain(
            FontFallbackBundled,
            "선택한 글꼴 “{family}”을(를) 사용할 수 없어 번들 대체 “{fallback}”을(를) 표시합니다. 선택은 유지됩니다.",
        ),
        RawMessage::plain(
            FontFallbackPlatform,
            "선택한 글꼴 “{family}”을(를) 사용할 수 없어 플랫폼 기본값을 표시합니다. 선택은 유지됩니다.",
        ),
        RawMessage::plain(
            FontInvalidPreference,
            "저장된 글꼴 설정이 잘못되어 변경하지 않았습니다. 이 세션에서는 기본값을 사용합니다.",
        ),
        RawMessage::plain(
            FontFutureSource,
            "저장된 글꼴 설정이 더 새로운 형식을 사용합니다. 이 버전에서는 글꼴 설정이 읽기 전용입니다.",
        ),
        RawMessage::plain(FontSaving, "글꼴 설정 저장 중…"),
        RawMessage::plain(
            FontSaved,
            "글꼴 설정을 저장했습니다. 미리 보기만 — 아직 앱 뷰에 적용되지 않았습니다.",
        ),
        RawMessage::plain(
            FontSavedSession,
            "이 세션에만 저장했습니다. 미리 보기만 — 아직 앱 뷰에 적용되지 않았습니다.",
        ),
        RawMessage::plain(
            FontSaveUncertain,
            "저장 결과가 불확실합니다. 이 글꼴 설정은 이 세션의 미리 보기에만 적용됩니다.",
        ),
        RawMessage::plain(HomeNewMd, "새 Markdown(.md)"),
        RawMessage::plain(HomeNewMdx, "새 Markdown(.mdx)"),
        RawMessage::plain(HomeNewLatex, "새 LaTeX 문서"),
        RawMessage::plain(HomeOpenLatex, "LaTeX 파일 열기(메모리 전용)…"),
        RawMessage::plain(TexTabTitle, "제목 없는 LaTeX"),
        RawMessage::plain(TexEditorLabel, "LaTeX 소스"),
        RawMessage::plain(TexSourceBadge, "LaTeX 소스 — 메모리 전용"),
        RawMessage::plain(TexUndo, "LaTeX 편집 실행 취소"),
        RawMessage::plain(TexRedo, "LaTeX 편집 다시 실행"),
        RawMessage::plain(TexOpenPending, "파일 선택을 기다리는 중…"),
        RawMessage::plain(
            TexOpenCancelled,
            "파일을 선택하지 않아 탭을 추가하지 않았습니다.",
        ),
        RawMessage::plain(
            TexOpenNotTex,
            "선택한 파일이 .tex 파일이 아니어서 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            TexOpenTooLarge,
            "선택한 파일이 메모리 전용 열기 한도를 초과하여 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            TexOpenInvalidText,
            "선택한 파일이 NUL 문자를 포함하지 않는 일반 UTF-8 텍스트가 아니어서 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            TexOpenUnreadable,
            "선택한 파일을 읽을 수 없어 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            TexOpenStateChanged,
            "창 상태가 바뀌어 파일을 열지 않았고 탭도 추가하지 않았습니다.",
        ),
        RawMessage::plain(
            TexOpenExhausted,
            "메모리 열기 순번을 모두 사용하여 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(HomeOpenDiskFile, "Markdown 파일 열기…"),
        RawMessage::plain(
            NoteStatusClean,
            "저장되지 않은 변경 사항 없음(메모리 전용, 저장되지 않음)",
        ),
        RawMessage::plain(
            NoteStatusDirty,
            "저장되지 않은 변경 사항 — 메모리 전용, 저장되지 않음",
        ),
        RawMessage::plain(
            NoteStatusCleanSaved,
            "저장되지 않은 변경 사항 없음(파일에 저장됨).",
        ),
        RawMessage::plain(
            NoteStatusDirtySaved,
            "저장되지 않은 변경 사항 — 파일에 저장되지 않음.",
        ),
        RawMessage::plain(
            NoteStatusComposing,
            "조합 입력 대기 중(프리편집은 문서 텍스트가 아님)",
        ),
        RawMessage::plain(
            NoteStatusReconciling,
            "저장 결과 미확인 — 저장 및 닫기가 차단됨.",
        ),
        RawMessage::plain(NoteTabCloseLabel, "#{display} {title} 닫기"),
        RawMessage::plain(
            NoteCloseTabTitle,
            "#{display} {title}을(를) 닫을까요? 이 탭을 닫으면 저장되지 않은 변경 사항이 사라집니다.",
        ),
        RawMessage::plain(
            NoteCloseWindowTitle,
            "#{display} {title}에 저장되지 않은 변경 사항이 있습니다. 창을 닫을까요?",
        ),
        RawMessage::plain(NoteCloseSaveDisabled, "저장(사용 안 함)"),
        RawMessage::plain(NoteCloseSaveCopy, "사본 저장…"),
        RawMessage::plain(NoteCloseDiscard, "변경 사항 버리기"),
        RawMessage::plain(NoteCloseCancel, "취소"),
        RawMessage::plain(HomeCheckDataLocations, "데이터 위치 확인"),
        RawMessage::plain(
            DataLocationCheckNote,
            "제안된 두 데이터 위치와 대기 중인 마이그레이션 의도 마커를 읽기 전용으로 확인합니다. 아무것도 선택, 검증, 생성 또는 마이그레이션되지 않습니다.",
        ),
        RawMessage::plain(DataLocationStatusChecking, "확인 중"),
        RawMessage::plain(DataLocationStatusAbsent, "없음"),
        RawMessage::plain(DataLocationStatusPresentUnverified, "있음(미검증)"),
        RawMessage::plain(DataLocationStatusFailed, "실패"),
        RawMessage::plain(
            DataLocationPreviewLegacy,
            "레거시 데이터 미리 보기(읽기 전용)",
        ),
        RawMessage::plain(
            DataLocationReviewIntent,
            "대기 중인 마이그레이션 의도 검토(읽기 전용)",
        ),
        RawMessage::plain(DataLocationRetry, "다시 시도"),
        RawMessage::plain(DataLocationCancel, "취소"),
        RawMessage::plain(StartupCreateEmptyEntry, "빈 데이터 폴더 만들기…"),
        RawMessage::plain(StartupObserveExistingEntry, "기존 데이터 폴더 관찰…"),
        RawMessage::plain(StartupConfirm, "확인"),
        RawMessage::plain(StartupRetryCheck, "확인 다시 시도"),
        RawMessage::plain(StartupCancelCheck, "확인 취소"),
        RawMessage::plain(StartupCreateTitle, "빈 데이터 폴더 만들기"),
        RawMessage::plain(
            StartupCreateNote,
            "확인된 위치와 제한된 대상 하나만 표시됩니다. 아무것도 열거나 연결하지 않습니다.",
        ),
        RawMessage::plain(StartupCreateSingleTarget, "단일 대상"),
        RawMessage::plain(
            StartupCreateImpact,
            "빈 폴더와 루트 기록만 생성합니다. 파일을 열지 않고 마이그레이션을 실행하지 않으며, 설정, 문서 또는 서비스도 연결하지 않습니다.",
        ),
        RawMessage::plain(
            StartupCreateBoundary,
            "누락된 상위 폴더를 만들지 않으며, 설정, 데이터베이스, 인덱스, 파일, 마이그레이션 또는 서비스를 열거나 연결하지 않습니다.",
        ),
        RawMessage::plain(StartupCreateRunningTitle, "빈 데이터 폴더를 만드는 중"),
        RawMessage::plain(
            StartupCreateRunningMessage,
            "단일 빈 폴더와 루트 기록을 생성하는 중…",
        ),
        RawMessage::plain(
            StartupCreateCancelRequested,
            "취소가 요청되었습니다. 생성 작업이 중지되기를 기다리는 중…",
        ),
        RawMessage::plain(
            StartupCreateResultBoundary,
            "이 결과는 제한된 구조 보고서일 뿐이며 설정, 문서 또는 서비스는 연결되지 않습니다.",
        ),
        RawMessage::plain(StartupObserveTitle, "기존 데이터 폴더 관찰(읽기 전용)"),
        RawMessage::plain(
            StartupObserveRunningMessage,
            "기존 폴더 기록 구조를 아무것도 생성하거나 변경하지 않고 읽는 중…",
        ),
        RawMessage::plain(
            StartupObserveBoundary,
            "관찰은 읽기 전용 구조 보고서일 뿐이며 서비스 권한을 부여하지 않고 생성 영수증도 아닙니다.",
        ),
        RawMessage::plain(StartupKindSuccess, "성공"),
        RawMessage::plain(StartupKindNoChange, "변경 없음"),
        RawMessage::plain(StartupKindAlreadyPresent, "이미 존재함"),
        RawMessage::plain(StartupKindMayHaveChanged, "변경되었을 수 있음"),
        RawMessage::plain(StartupKindUncertain, "불확실"),
        RawMessage::plain(StartupKindFailed, "실패"),
        RawMessage::plain(StartupKindStale, "만료됨"),
        RawMessage::plain(StartupKindBusy, "사용 중"),
        RawMessage::plain(StartupKindRejected, "거부됨"),
        RawMessage::plain(StartupKindObserved, "관찰됨"),
        RawMessage::plain(VerifiedCreateEntry, "데이터 폴더를 만들어 사용…"),
        RawMessage::plain(VerifiedVerifyEntry, "데이터 폴더를 검증하고 사용…"),
        RawMessage::plain(VerifiedConfirmCreateTitle, "데이터 폴더를 만들어 사용"),
        RawMessage::plain(VerifiedConfirmVerifyTitle, "데이터 폴더를 검증하고 사용"),
        RawMessage::plain(
            VerifiedConfirmCreateImpact,
            "빈 데이터 폴더와 루트 기록만 생성한 다음 이 세션에 대해 폴더를 승인합니다. 파일은 마이그레이션되거나 열리지 않으며, 설정, 문서 또는 서비스도 연결되지 않습니다.",
        ),
        RawMessage::plain(
            VerifiedConfirmVerifyImpact,
            "기존 데이터 폴더 기록을 검증하고 이 세션에 대해 폴더를 승인합니다. 아무것도 생성, 덮어쓰기 또는 삭제되지 않으며 설정, 문서 또는 서비스도 연결되지 않습니다.",
        ),
        RawMessage::plain(VerifiedActionCreateAndUse, "만들어 사용"),
        RawMessage::plain(VerifiedActionVerifyAndUse, "검증하고 사용"),
        RawMessage::plain(VerifiedRunningTitle, "데이터 폴더 승인 중"),
        RawMessage::plain(
            VerifiedRunningMessage,
            "확인된 데이터 폴더를 이 세션에 대해 승인하는 중…",
        ),
        RawMessage::plain(
            VerifiedRunningCancelRequested,
            "취소가 요청되었습니다. 승인 작업이 중지되기를 기다리는 중…",
        ),
        RawMessage::plain(
            VerifiedReadyStatus,
            "데이터 폴더가 이 세션에 대해 승인되었습니다. 설정, 문서 또는 서비스는 연결되지 않았습니다.",
        ),
        RawMessage::plain(
            VerifiedInvalidStatus,
            "데이터 폴더 승인이 더 이상 최신이 아닙니다. 설정, 문서 또는 서비스는 연결되지 않았습니다.",
        ),
        RawMessage::plain(VerifiedRecheck, "데이터 폴더 다시 확인"),
        RawMessage::plain(StartupKindAuthorized, "승인됨"),
        RawMessage::plain(StartupKindRefused, "거부됨"),
        RawMessage::plain(StartupKindIndeterminate, "불확실"),
        RawMessage::plain(StartupKindCancelled, "취소됨"),
        RawMessage::plain(StartupPendingCount, "대기 중인 열기: {count}"),
        RawMessage::plain(
            StartupPendingRejectedCount,
            "명령줄 인수 {count}개가 거부되었습니다. 대기열에 추가된 항목이 없습니다.",
        ),
        RawMessage::plain(StartupPendingFirstId, "첫 번째 요청 ID: {id}"),
        RawMessage::plain(
            StartupPendingNotOpened,
            "아직 열지 않음 — 대기 중인 열기는 검증된 데이터 루트를 기다립니다.",
        ),
        RawMessage::plain(
            StartupPendingRootUnverified,
            "데이터 루트가 아직 검증되지 않았습니다. 파일을 읽지 않았습니다.",
        ),
        RawMessage::plain(
            StartupPendingNotKept,
            "대기 중인 열기는 종료 후 유지되지 않습니다.",
        ),
        RawMessage::plain(StartupPendingCancelFirst, "첫 번째 대기 중인 열기 취소"),
        RawMessage::plural(SelectionCount, &PLURAL),
        RawMessage::plain(TexOutlineToggle, "개요"),
        RawMessage::plain(TexOutlineEmpty, "섹션 또는 포함 명령을 찾을 수 없습니다."),
        RawMessage::plain(TexOutlineTruncated, "일부 구조 항목을 생략했습니다."),
    ];
    entries.extend(super::startup_surfaces::ko::entries());
    entries.extend(super::data_location_check::ko::entries());
    entries.extend(super::tex_save::ko::entries());
    entries.extend(super::tex_copy::ko::entries());
    entries.extend(super::tex_project::ko::entries());
    entries.extend(super::note_overlays::ko::entries());
    entries.extend(super::note_home::ko::entries());
    entries.extend(super::note_actions::ko::entries());
    entries.extend(super::note_save::ko::entries());
    entries.extend(super::note_save_history::ko::entries());
    entries.extend(super::engine_startup::ko::entries());
    entries.extend(super::writer::ko::entries());
    entries
}
