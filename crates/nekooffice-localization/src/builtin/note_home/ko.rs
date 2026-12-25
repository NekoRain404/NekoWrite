use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(
            NoteHomeMarkdownNotice,
            "Markdown 소스: 탭을 만들거나, 메모리 사본을 열거나, 디스크에서 Markdown 파일을 엽니다. 디스크에서 연 파일을 저장하면 안전 검사 후 해당 파일이 업데이트됩니다. 새 파일을 만들려면 사본 저장을 사용하세요.",
        ),
        RawMessage::plain(
            NoteTemplatesNotice,
            "이 슬라이스에서는 템플릿이 연결되지 않았습니다(보관함 또는 카탈로그 없음). 템플릿 페이지를 방문하는 동안 Markdown 탭은 열린 상태로 유지되며, Home에서 새로 만들거나 여세요.",
        ),
        RawMessage::plain(NoteOpenMemoryLabel, "Markdown 파일 열기(메모리 전용)…"),
        RawMessage::plain(NoteOpenPending, "파일 선택을 기다리는 중…"),
        RawMessage::plain(
            NoteOpenCancelled,
            "파일을 선택하지 않아 탭을 추가하지 않았습니다.",
        ),
        RawMessage::plain(NoteOpenReading, "선택한 파일을 읽는 중…"),
        RawMessage::plain(
            NoteNewFailed,
            "새 메모리 탭을 열 수 없습니다. 메모리 내 문서 순번을 모두 사용했습니다.",
        ),
        RawMessage::plain(
            NoteOpenedCopyNotice,
            "메모리 사본으로만 열었습니다. 원본 파일은 수정되지 않습니다. 저장하면 새 파일에 쓰며 원본을 덮어쓰지 않습니다.",
        ),
        RawMessage::plain(
            NoteOpenedDiskNotice,
            "원본 파일에서 열었습니다. 저장하면 안전 검사 후 이 파일에 다시 씁니다. 새 파일을 만들려면 사본 저장을 사용하세요.",
        ),
        RawMessage::plain(NoteEditorLabel, "Markdown 소스"),
        RawMessage::plain(NoteEditorPlaceholder, "Markdown 소스 입력…"),
        RawMessage::plain(NoteMemorySourceTitle, "메모리 소스(저장되지 않음)"),
        RawMessage::plain(NoteDocumentSourceTitle, "문서 소스"),
        RawMessage::plain(
            NoteEditRejected,
            "편집이 거부되어 소스를 마지막으로 수락된 메모리 텍스트로 되돌렸습니다.",
        ),
        RawMessage::plain(NoteRevision, "리비전 {revision}"),
        RawMessage::plain(NoteUntitledMd, "제목 없는 MD"),
        RawMessage::plain(NoteUntitledMdx, "제목 없는 MDX"),
        RawMessage::plain(
            NoteInputPending,
            "먼저 입력기 조합을 완료(Enter)하거나 취소(Esc)하세요.",
        ),
        RawMessage::plain(
            NoteOpenTooLargeMemory,
            "선택한 파일이 메모리 전용 8 MiB 한도를 초과하여 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteOpenNotMarkdown,
            "선택한 파일이 .md 또는 .mdx 파일이 아니어서 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteOpenInvalidText,
            "선택한 파일이 유효한 UTF-8 텍스트가 아니어서 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteOpenUnreadable,
            "선택한 파일을 읽을 수 없어 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteOpenStateChanged,
            "창 상태가 바뀌어 파일을 열지 않았고 탭도 추가하지 않았습니다.",
        ),
        RawMessage::plain(
            NoteOpenTicketExhausted,
            "메모리 티켓을 모두 사용하여 파일 선택을 시작할 수 없었고 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteOpenSequenceExhausted,
            "새 메모리 탭을 열 수 없습니다. 메모리 내 문서 순번을 모두 사용했습니다.",
        ),
        RawMessage::plain(
            NoteDiskDialogUnavailable,
            "파일 대화상자를 사용할 수 없어 탭을 추가하지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskPathInvalid,
            "선택한 경로를 Markdown 파일로 사용할 수 없어 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskTooLarge,
            "선택한 파일이 8 MiB 열기 한도를 초과하여 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskMissing,
            "선택한 파일이 더 이상 존재하지 않아 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskUnsafe,
            "선택한 경로가 안전한 일반 파일이 아니어서 열지 않았고 탭도 추가하지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskUnsafePath,
            "선택한 경로에 심볼릭 링크가 포함되어 있어 따르지 않았고 탭도 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskParentMissing,
            "선택한 파일의 폴더가 더 이상 존재하지 않아 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskParentNotDirectory,
            "선택한 파일의 상위 항목이 디렉터리가 아니어서 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskPermission,
            "선택한 파일을 읽을 수 없었습니다(권한 거부). 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskUnsupported,
            "이 시스템에서 선택한 파일을 안전하게 열 수 없어 대체 방법을 시도하지 않았고 탭도 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskChanged,
            "읽는 동안 선택한 파일이 변경되어 탭을 열지 않았습니다. 다시 열어 재시도하세요.",
        ),
        RawMessage::plain(
            NoteDiskSequenceExhausted,
            "새 파일 탭을 열 수 없습니다. 메모리 내 문서 순번을 모두 사용했습니다.",
        ),
        RawMessage::plain(
            NoteDiskBusy,
            "다른 파일 작업이 아직 끝나지 않아 탭을 열지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskFormatConflict,
            "선택한 파일이 다른 Markdown 형식으로 이미 열려 있어 탭을 추가하지 않았습니다.",
        ),
        RawMessage::plain(
            NoteDiskWorkerPanic,
            "파일 열기 작업자가 예기치 않게 중지되어 탭을 추가하지 않았습니다.",
        ),
    ]
}
