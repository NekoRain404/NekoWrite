use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        NoteSaveHistoryAction => "저장 기록…",
        NoteSaveHistoryTitle => "저장 기록",
        NoteSaveHistoryDescription => "이 파일을 덮어쓰기 전에 저장된 버전입니다. 복원하면 새 사본이 만들어지며 현재 파일이나 이 탭은 변경되지 않습니다.",
        NoteSaveHistoryEmpty => "이 파일에 저장된 버전이 아직 없습니다.",
        NoteSaveHistoryLoading => "저장 기록을 불러오는 중…",
        NoteSaveHistoryUnavailable => "현재 데이터 폴더에서는 저장 기록을 사용할 수 없습니다. 파일은 변경되지 않았습니다.",
        NoteSaveHistoryLoadFailed => "저장 기록을 불러올 수 없습니다. 다시 시도하세요.",
        NoteSaveHistoryEarlierPath => "이전 경로 기록 — 복원하기 전에 확인하세요",
        NoteSaveHistoryConfirm => "이 버전들은 이 경로의 다른 파일에 속할 수 있습니다. 그래도 사본으로 복원…",
        NoteSaveHistoryUnreconciled => "미조정 — 안전을 위해 보존",
        NoteSaveHistoryProtected => "보호됨",
        NoteSaveHistoryRestore => "사본으로 복원…",
        NoteSaveHistoryRestoreConfirm => "그래도 사본으로 복원…",
        NoteSaveHistoryRestoring => "기록 버전을 복원하는 중…",
        NoteSaveHistoryRetry => "다시 시도",
        NoteSaveHistoryTicketExhausted => "메모리 내 티켓을 모두 사용하여 기록 작업을 시작할 수 없습니다.",
        NoteSaveHistoryVersionRow => "버전 {sequence} · {bytes}바이트 · {captured_at_ms} ms",
        NoteSaveHistoryCurrentDocument => "현재 문서",
        NoteSaveHistoryRestoreTargetExists => "해당 위치에 파일이 이미 있습니다. 새 이름을 선택하세요. 아무것도 덮어쓰지 않았습니다.",
        NoteSaveHistoryRestoreExpired => "이 기록 버전은 더 이상 사용할 수 없습니다. 저장 기록을 다시 여세요.",
        NoteSaveHistoryRestoreIntegrity => "이 기록 버전은 무결성 검사를 통과하지 못해 복원되지 않았습니다.",
        NoteSaveHistoryRestoreCancelled => "복원이 취소되었습니다. 사본이 만들어지지 않았습니다.",
        NoteSaveHistoryRestoreStale => "선택한 기록 버전 또는 문서가 변경되었습니다. 사본이 만들어지지 않았습니다.",
        NoteSaveHistoryRestoreCreateFailed => "사본을 만들 수 없습니다. 현재 파일과 탭은 변경되지 않았습니다.",
        NoteSaveHistoryRestoreTooLarge => "이 기록 버전은 현재 8 MB 사본 한도를 초과하여 복원되지 않았습니다.",
        NoteSaveHistoryRestoreDialogFailed => "복원 대화 상자를 사용할 수 없습니다. 사본이 만들어지지 않았습니다.",
        NoteSaveHistoryRestoreExtension => "선택한 파일 이름은 .md 또는 .mdx로 끝나야 합니다. 사본이 만들어지지 않았습니다.",
        NoteSaveHistoryRestorePathInvalid => "선택한 경로는 새 파일로 사용할 수 없습니다. 사본이 만들어지지 않았습니다.",
        NoteSaveHistoryRestoreReadbackMismatch => "사본이 선택한 위치에 만들어졌지만 내용이 선택한 기록 버전과 일치하지 않아 열리지 않았습니다. 사본은 보존되었습니다.",
        NoteSaveHistoryRestoreReadbackUnverified => "사본이 선택한 위치에 만들어졌지만 확인할 수 없어 열리지 않았습니다. 사본은 보존되었습니다.",
        NoteSaveHistoryRestoreOpenFailed => "사본이 선택한 위치에 만들어졌지만 새 탭에서 열 수 없었습니다. 사본은 보존되었습니다. 현재 파일과 탭은 변경되지 않았습니다.",
        NoteSaveHistoryRestoreBusy => "다른 파일 작업이 아직 끝나지 않았습니다. 사본이 만들어지지 않았습니다.",
    }
}
