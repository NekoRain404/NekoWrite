use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexSave, "저장…"),
        RawMessage::plain(TexSavePending, "저장 위치를 선택하세요…"),
        RawMessage::plain(TexSaveRunning, "저장 중…"),
        RawMessage::plain(TexSaveSaved, "선택한 파일에 저장했습니다."),
        RawMessage::plain(
            TexSaveStillDirty,
            "캡처한 버전을 저장했지만 이후 편집 내용은 아직 저장되지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveCancelled,
            "저장을 취소했으며 파일을 쓰지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveExists,
            "선택한 파일이 이미 있어 아무것도 덮어쓰지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveNotCreated,
            "파일을 저장할 수 없어 아무 파일도 쓰지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveNotTex,
            "선택한 파일 이름은 .tex로 끝나야 하며 파일을 쓰지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveUnknown,
            "저장 결과를 확인할 수 없습니다. 선택한 파일이 생성되었을 수도 있습니다. 결과를 알 수 없어 저장과 닫기가 차단되었습니다.",
        ),
        RawMessage::plain(TexSaveBound, "저장되지 않은 변경 사항이 없습니다."),
        RawMessage::plain(
            TexSaveBlocked,
            "다른 작업이 진행 중이라 저장할 수 없습니다.",
        ),
        RawMessage::plain(
            TexSaveNotStarted,
            "저장을 시작할 수 없어 파일을 쓰지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveStale,
            "탭이 바뀌어 저장 결과를 적용할 수 없습니다. 파일이 생성되었을 수도 있습니다. 다시 시도하기 전에 확인하세요.",
        ),
        RawMessage::plain(TexSaveBoundAction, "저장"),
        RawMessage::plain(TexSaveReplaced, "파일에 저장했습니다."),
        RawMessage::plain(
            TexSaveReplaceCancelled,
            "저장을 취소했으며 아무것도 덮어쓰지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveReplaceUnknown,
            "저장 결과를 확인할 수 없습니다. 파일이 바뀌었을 수도 있습니다. 결과를 알 수 없어 저장과 닫기가 차단되었습니다.",
        ),
        RawMessage::plain(
            TexSaveReplaceNotStarted,
            "저장을 시작할 수 없었으며 아무것도 덮어쓰지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveReplaceStale,
            "탭이 바뀌어 저장 결과를 적용할 수 없습니다. 파일이 바뀌었을 수도 있습니다. 다시 시도하기 전에 확인하세요.",
        ),
        RawMessage::plain(
            TexSaveReplacedStale,
            "파일은 바뀌었지만 저장 결과를 적용하기 전에 탭이 변경되었습니다. 이 탭은 저장됨으로 표시되지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveNoBaseline,
            "검증된 기준선을 사용할 수 없어 이 파일을 저장할 수 없습니다. 아무것도 덮어쓰지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveChanged,
            "마지막 저장 이후 디스크의 파일이 변경되었습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveMissing,
            "저장된 파일 또는 해당 폴더가 더 이상 존재하지 않습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveUnsafe,
            "저장된 파일 또는 해당 폴더를 안전하게 바꿀 수 없습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.",
        ),
        RawMessage::plain(
            TexSavePermission,
            "파일을 덮어쓸 수 없습니다. 권한이 거부되었습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveReplaceFailed,
            "운영 체제 오류로 파일을 덮어쓸 수 없었습니다. 아무것도 덮어쓰지 않았습니다. 편집 내용은 아직 저장되지 않았습니다.",
        ),
        RawMessage::plain(
            TexSaveTooLarge,
            "문서가 8 MiB 저장 한도를 초과했습니다. 아무것도 덮어쓰지 않았습니다.",
        ),
    ]
}
