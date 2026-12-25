use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexCopyAction, "사본 저장…"),
        RawMessage::plain(TexCopyPending, "새 파일 경로를 선택하세요…"),
        RawMessage::plain(TexCopyRunning, "사본을 저장하는 중…"),
        RawMessage::plain(
            TexCopySaved,
            "이 작업을 시작했을 때의 소스 사본을 선택한 새 파일에 저장했습니다. 이 탭과 저장 상태는 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            TexCopyCancelled,
            "사본 저장을 취소했으며 파일을 쓰지 않았습니다.",
        ),
        RawMessage::plain(
            TexCopyNotCreated,
            "사본을 쓸 수 없었으며 새 파일이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            TexCopyUnknown,
            "사본 결과를 확인할 수 없습니다. 선택한 파일이 존재할 수도 있고 없을 수도 있습니다. 다시 시도하기 전에 경로를 확인하세요. 이 탭은 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            TexCopyNotStarted,
            "사본 저장을 시작할 수 없었으며 파일을 쓰지 않았습니다.",
        ),
    ]
}
