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
        RawMessage::plain(
            TexSaveBound,
            "이 파일은 이미 생성되었으며 이 슬라이스에서는 추가 저장을 제공하지 않습니다.",
        ),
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
    ]
}
