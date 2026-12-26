use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenWriter, "DOCX/ODT 열기…"),
        RawMessage::plain(WriterOpenPending, "DOCX 또는 ODT 파일 선택을 기다리는 중…"),
        RawMessage::plain(WriterOpenReading, "DOCX/ODT 미리보기를 읽는 중…"),
        RawMessage::plain(
            WriterOpenCancelled,
            "열기가 취소되었습니다. 탭이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterOpenUnsupported,
            "이 미리보기에서는 .docx 및 .odt 파일만 열 수 있습니다.",
        ),
        RawMessage::plain(
            WriterOpenTooLarge,
            "선택한 문서가 미리보기 크기 또는 보관 한도를 초과합니다. 탭이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterOpenInvalid,
            "선택한 파일이 유효한 DOCX 또는 ODT 문서가 아닙니다. 탭이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterOpenPasswordProtected,
            "이 미리보기는 암호로 보호된 문서를 지원하지 않습니다. 탭이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterOpenStateChanged,
            "창이 변경되어 문서를 열 수 없습니다. 탭이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterOpenExhausted,
            "열기 요청 시퀀스가 소진되어 문서를 열 수 없습니다. 탭이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterOpenFailed,
            "문서 미리보기를 준비할 수 없습니다. 탭이 생성되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterOpenLimitReached,
            "Writer 미리보기 한도에 도달했습니다. 먼저 미리보기 탭을 닫으세요.",
        ),
        RawMessage::plain(WriterPreviewBadge, "읽기 전용 텍스트 미리보기"),
        RawMessage::plain(
            WriterPreviewNotice,
            "읽기 전용 일반 텍스트 미리보기입니다. 서식, 표, 이미지, 머리글/바닥글, 수식, 캐시 없는 필드, 변경 내용 추적의 삭제, 숨겨진 텍스트는 표시되지 않습니다.",
        ),
        RawMessage::plain(
            WriterPreviewTruncated,
            "미리보기가 처음 262,144자로 잘렸습니다. 복사본 저장은 원본 파일 전체를 기록합니다.",
        ),
        RawMessage::plain(WriterCopy, "복사본 저장…"),
        RawMessage::plain(WriterCopyPending, "저장 위치를 기다리는 중…"),
        RawMessage::plain(WriterCopyRunning, "복사본을 저장하는 중…"),
        RawMessage::plain(WriterCopySaved, "원본 파일을 선택한 경로에 복사했습니다."),
        RawMessage::plain(
            WriterCopyCancelled,
            "복사본 저장이 취소되었습니다. 파일이 기록되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterCopyExists,
            "선택한 파일이 이미 있습니다. 아무것도 덮어쓰지 않았습니다.",
        ),
        RawMessage::plain(
            WriterCopyNotCreated,
            "복사본을 만들 수 없습니다. 파일이 기록되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterCopyWrongType,
            "선택한 파일 이름은 원본의 .docx 또는 .odt 확장자를 유지해야 합니다. 파일이 기록되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterCopyUnknown,
            "복사본 결과를 확인할 수 없습니다. 선택한 파일이 존재할 수도 있고 없을 수도 있습니다. 다시 시도하기 전에 확인하세요.",
        ),
        RawMessage::plain(
            WriterCopyNotStarted,
            "복사본 저장을 시작할 수 없습니다. 파일이 기록되지 않았습니다.",
        ),
        RawMessage::plain(
            WriterCopyStale,
            "탭이 변경되어 복사본 결과를 적용할 수 없습니다. 파일이 생성되었을 수 있습니다. 다시 시도하기 전에 확인하세요.",
        ),
        RawMessage::plain(
            WriterCopyBlocked,
            "다른 작업이 진행 중이어서 복사본을 저장할 수 없습니다.",
        ),
    ]
}
