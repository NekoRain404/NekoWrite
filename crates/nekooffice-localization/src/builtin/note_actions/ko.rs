use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSaveCopyAction, "새 파일에 사본 저장…"),
        RawMessage::plain(NoteSaveCopyPending, "새 파일 경로를 기다리는 중…"),
        RawMessage::plain(NoteSaveCopyRunning, "사본 저장 중…"),
        RawMessage::plain(
            NoteCopySaved,
            "선택한 새 파일에 사본을 저장했습니다. 이 문서와 저장 상태는 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopySavedPromptSingle,
            "선택한 새 파일에 사본을 저장했습니다. 이 탭에는 아직 저장되지 않은 변경 사항이 있습니다. 닫으려면 변경 사항 버리기를, 탭을 유지하려면 취소를 선택하세요.",
        ),
        RawMessage::plain(
            NoteCopySavedPromptWindow,
            "선택한 새 파일에 사본을 저장했습니다. 이 탭에는 아직 저장되지 않은 변경 사항이 있습니다. 닫기 작업을 계속하려면 변경 사항 버리기를, 탭을 유지하려면 취소를 선택하세요.",
        ),
        RawMessage::plain(
            NoteCopyCancelled,
            "사본 저장이 취소되었습니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyDialogUnavailable,
            "저장 대화상자를 사용할 수 없습니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyPathInvalid,
            "선택한 경로를 새 파일로 사용할 수 없습니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyExtension,
            "선택한 파일 이름은 .md 또는 .mdx로 끝나야 합니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyTooLarge,
            "노트가 8 MiB 사본 한도를 초과합니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyTargetExists,
            "선택한 파일이 이미 있습니다. 아무것도 덮어쓰지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyTargetConflict,
            "선택한 경로를 새 파일로 안전하게 사용할 수 없습니다. 아무것도 덮어쓰거나 작성하지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyParentMissing,
            "선택한 파일의 폴더가 더 이상 존재하지 않습니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyParentNotDirectory,
            "선택한 파일의 상위 항목이 디렉터리가 아닙니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopySymlink,
            "선택한 경로는 심볼릭 링크이거나 심볼릭 링크를 포함합니다. 따르지 않았고 파일도 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyPermission,
            "선택한 폴더에 쓸 수 없었습니다(권한 거부). 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyUnsupported,
            "필요한 안전한 생성 전용 열기가 여기에서 지원되지 않습니다. 대체 방법을 시도하지 않았고 파일도 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyOsError,
            "운영 체제 오류로 인해 사본을 쓸 수 없었습니다. 파일이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyCancelledPrePublish,
            "파일이 게시되기 전에 사본 저장이 취소되었습니다. 새 파일이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyNotPublished,
            "사본을 쓸 수 없었습니다. 새 파일이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyUnconfirmed,
            "사본을 확인할 수 없었습니다. 선택한 파일이 존재하거나 존재하지 않을 수 있습니다. 다시 시도하기 전에 경로를 확인하세요.",
        ),
        RawMessage::plain(
            NoteCopyStateChanged,
            "창 상태가 바뀌어 사본이 시작되지 않았습니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyBusy,
            "다른 사본 작업이 아직 끝나지 않았습니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyTicketExhausted,
            "메모리 티켓을 모두 사용하여 사본 저장을 시작할 수 없었습니다. 파일이 작성되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteCopyWorkerPanic,
            "사본 작업자가 예기치 않게 중지되었습니다. 선택한 파일이 존재하거나 존재하지 않을 수 있습니다. 경로를 확인하세요.",
        ),
        RawMessage::plain(NoteUndo, "실행 취소"),
        RawMessage::plain(NoteRedo, "다시 실행"),
        RawMessage::plain(
            NoteHistoryRevisionExhausted,
            "리비전 순번을 모두 사용하여 텍스트를 변경할 수 없었습니다. 기록은 변경되지 않았습니다.",
        ),
        RawMessage::plain(NoteRenameAction, "이름 바꾸기…"),
        RawMessage::plain(NoteRenameInputLabel, "문서 제목"),
        RawMessage::plain(NoteRenameConfirm, "제목 저장"),
        RawMessage::plain(
            NoteRenameEmpty,
            "제목을 입력하세요. 제목은 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteRenameTooLong,
            "제목이 너무 깁니다. 제목은 변경되지 않았습니다.",
        ),
        RawMessage::plain(
            NoteRenameTabMissing,
            "탭이 더 이상 열려 있지 않습니다. 제목은 변경되지 않았습니다.",
        ),
    ]
}
