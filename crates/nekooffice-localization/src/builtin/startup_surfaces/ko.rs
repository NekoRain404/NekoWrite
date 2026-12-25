use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(MigrationIntentAction, "마이그레이션 의도 기록…"),
        RawMessage::plain(MigrationIntentConfirmTitle, "마이그레이션 의도 기록"),
        RawMessage::plain(
            MigrationIntentConfirmNote,
            "대기 중인 마이그레이션 의도 마커만 생성합니다. 데이터는 복사되지 않으며 폴더도 검증, 선택 또는 마이그레이션되지 않습니다.",
        ),
        RawMessage::plain(MigrationIntentTargetLabel, "제안된 위치(없음)"),
        RawMessage::plain(
            MigrationIntentMarkerLabel,
            "대기 중인 마이그레이션 의도 마커(없음, 생성 예정)",
        ),
        RawMessage::plain(
            MigrationIntentImpact,
            "대기 중인 마이그레이션 의도 마커만 생성됩니다. 마이그레이션 데이터는 복사되지 않고 폴더도 검증, 선택 또는 변경되지 않으며 설정, 문서 또는 서비스도 열리지 않습니다.",
        ),
        RawMessage::plain(MigrationIntentConfirmAction, "의도 기록"),
        RawMessage::plain(MigrationIntentRunningTitle, "마이그레이션 의도 기록 중"),
        RawMessage::plain(
            MigrationIntentRunningMessage,
            "대기 중인 마이그레이션 의도 마커를 생성하는 중…",
        ),
        RawMessage::plain(
            MigrationIntentRunningCancelRequested,
            "취소가 요청되었습니다. 의도 작업이 중지되기를 기다리는 중…",
        ),
        RawMessage::plain(MigrationIntentOutcomeRecorded, "마이그레이션 의도 기록됨"),
        RawMessage::plain(
            MigrationIntentOutcomeAlreadyRecorded,
            "마이그레이션 의도가 이미 기록됨",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeNotConfirmed,
            "마이그레이션 의도 확인되지 않음",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeNotRecorded,
            "마이그레이션 의도 기록되지 않음",
        ),
        RawMessage::plain(LegacyPreviewTitle, "레거시 폴더 미리 보기(읽기 전용)"),
        RawMessage::plain(
            LegacyPreviewNote,
            "레거시 폴더의 최상위 항목을 읽기 전용으로 나열합니다. 파일 내용은 읽지 않습니다.",
        ),
        RawMessage::plain(
            LegacyPreviewBoundary,
            "항목이나 파일 내용은 복사, 생성, 수정 또는 마이그레이션되지 않습니다. 파일 시스템 접근 시간 메타데이터는 업데이트될 수 있습니다.",
        ),
        RawMessage::plain(
            LegacyPreviewRunningMessage,
            "최상위 항목을 나열하는 중(읽기 전용). 파일 내용은 읽지 않습니다.",
        ),
        RawMessage::plain(LegacyPreviewEmpty, "최상위 항목을 찾지 못했습니다."),
        RawMessage::plain(
            LegacyPreviewTruncated,
            "잘림: 최상위 항목의 제한된 접두사만 표시됩니다. 항목이 더 있을 수 있습니다.",
        ),
        RawMessage::plain(
            LegacyPreviewSymlinkNote,
            "심볼릭 링크 항목은 따라가지 않고 나열됩니다.",
        ),
        RawMessage::plain(
            LegacyPreviewSpecialNote,
            "특수 항목은 메타데이터만으로 나열되며 열거나 읽지 않습니다.",
        ),
        RawMessage::plain(
            LegacyPreviewSizeOverflow,
            "나열된 일반 파일 크기 합계가 너무 커서 안전하게 표시할 수 없습니다.",
        ),
        RawMessage::plain(LegacyPreviewCount, "나열된 최상위 항목: {count}"),
        RawMessage::plain(
            LegacyPreviewCountTruncated,
            "나열된 최상위 항목: {count}(잘림, 항목이 더 있을 수 있음)",
        ),
        RawMessage::plain(
            LegacyPreviewTypes,
            "나열된 유형: 디렉터리 {directories}, 일반 파일 {regular_files}, 심볼릭 링크 {symlinks}, FIFO {fifos}, 소켓 {sockets}, 블록 장치 {block_devices}, 문자 장치 {character_devices}, 알 수 없음 {unknown}",
        ),
        RawMessage::plain(
            LegacyPreviewSize,
            "나열된 일반 파일 크기(메타데이터만, 내용 읽지 않음): {bytes} 바이트",
        ),
        RawMessage::plain(
            LegacyPreviewSizePartial,
            "나열된 일반 파일 크기(메타데이터만, 내용 읽지 않음, 부분): {bytes} 바이트",
        ),
        RawMessage::plain(LegacyPreviewEntryKindDirectory, "디렉터리"),
        RawMessage::plain(LegacyPreviewEntryKindRegularFile, "일반 파일"),
        RawMessage::plain(LegacyPreviewEntryKindSymlink, "심볼릭 링크(따르지 않음)"),
        RawMessage::plain(LegacyPreviewEntryKindFifo, "FIFO(열지 않음)"),
        RawMessage::plain(LegacyPreviewEntryKindSocket, "소켓(열지 않음)"),
        RawMessage::plain(LegacyPreviewEntryKindBlockDevice, "블록 장치(열지 않음)"),
        RawMessage::plain(
            LegacyPreviewEntryKindCharacterDevice,
            "문자 장치(열지 않음)",
        ),
        RawMessage::plain(LegacyPreviewEntryKindUnknown, "알 수 없는 유형(열지 않음)"),
        RawMessage::plain(
            LegacyPreviewEntrySize,
            "크기: {bytes} 바이트(메타데이터만, 내용 읽지 않음)",
        ),
        RawMessage::plain(LegacyPreviewEntrySizeNotShown, "크기: 표시 안 함"),
        RawMessage::plain(
            ReconciliationTitle,
            "대기 중인 마이그레이션 의도(읽기 전용)",
        ),
        RawMessage::plain(
            ReconciliationNote,
            "대기 중인 마이그레이션 의도 마커를 읽기 전용으로 검토합니다. 아무것도 마이그레이션, 검증, 덮어쓰기 또는 삭제되지 않습니다.",
        ),
        RawMessage::plain(ReconciliationCurrentSourceLabel, "현재 레거시 위치(미검증)"),
        RawMessage::plain(ReconciliationCurrentTargetLabel, "현재 제안된 위치"),
        RawMessage::plain(
            ReconciliationMarkerLabel,
            "대기 중인 마이그레이션 의도 마커",
        ),
        RawMessage::plain(
            ReconciliationRunningMessage,
            "대기 중인 마이그레이션 의도 마커를 읽기 전용으로 읽는 중…",
        ),
        RawMessage::plain(ReconciliationRecordSourceLabel, "기록된 레거시 원본"),
        RawMessage::plain(ReconciliationRecordTargetLabel, "기록된 제안 대상"),
        RawMessage::plain(ReconciliationRecordFormat, "기록 형식: {format}"),
        RawMessage::plain(ReconciliationRecordConfirmation, "확인 버전: {version}"),
        RawMessage::plain(ReconciliationCopyReview, "검토 보고서 복사"),
        RawMessage::plain(StartupLegacyFolderUnverified, "레거시 폴더(미검증)"),
        RawMessage::plain(
            StartupRunningNoteWrite,
            "닫으면 Home으로 돌아갑니다. 이미 진행 중인 쓰기는 중단되지 않으며 늦게 도착한 결과는 버려집니다.",
        ),
        RawMessage::plain(
            StartupRunningNoteRead,
            "닫으면 Home으로 돌아갑니다. 이미 진행 중인 읽기는 중단되지 않으며 늦게 도착한 결과는 버려집니다.",
        ),
    ]
}
