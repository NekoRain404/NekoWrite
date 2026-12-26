use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenLatexFolder, "LaTeX 폴더 열기…"),
        RawMessage::plain(TexProjectPending, "프로젝트 폴더 선택을 기다리는 중…"),
        RawMessage::plain(TexProjectReading, "프로젝트 폴더를 읽는 중…"),
        RawMessage::plain(TexProjectConfirmTitle, "LaTeX 프로젝트 열기"),
        RawMessage::plain(TexProjectMainLabel, "기본 파일"),
        RawMessage::plain(TexProjectTreeLabel, "프로젝트 파일"),
        RawMessage::plain(
            TexProjectTreeTruncated,
            "파일 트리가 잘렸습니다. 제한된 부분만 표시됩니다.",
        ),
        RawMessage::plain(TexProjectConfirm, "기본 파일 열기"),
        RawMessage::plain(
            TexProjectCancelled,
            "프로젝트 열기가 취소되었습니다. 프로젝트 탭이 추가되지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectPathInvalid,
            "선택한 폴더 경로가 유효하지 않습니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectStateChanged,
            "창 상태가 변경되어 프로젝트가 열리지 않았습니다. 프로젝트 탭이 추가되지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectRootMissing,
            "선택한 폴더가 더 이상 존재하지 않습니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectRootNotDirectory,
            "선택한 경로가 폴더가 아닙니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectUnsafe,
            "프로젝트에 안전하지 않은 경로가 있습니다. 따르지 않았고 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectPermission,
            "프로젝트 폴더를 읽을 수 없습니다: 권한이 거부되었습니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectUnsupported,
            "이 시스템은 프로젝트 폴더를 안전하게 읽을 수 없습니다. 대체 경로는 시도되지 않았고 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectChanged,
            "읽는 동안 프로젝트가 변경되었습니다. 프로젝트 탭이 열리지 않았습니다. 다시 시도하세요.",
        ),
        RawMessage::plain(
            TexProjectFailed,
            "프로젝트 폴더를 읽을 수 없습니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectConfigMissing,
            "이 폴더에는 nekooffice.toml 프로젝트 파일이 없습니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectConfigInvalid,
            "nekooffice.toml이 유효하지 않습니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectConfigUnsupported,
            "nekooffice.toml이 지원되지 않는 스키마를 사용합니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectConfigTooLarge,
            "nekooffice.toml이 너무 큽니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectMainMissing,
            "설정된 기본 파일이 프로젝트 파일 트리에 없습니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectMainUnsafe,
            "설정된 기본 파일이 프로젝트 내의 안전한 일반 파일이 아닙니다. 프로젝트 탭이 열리지 않았습니다.",
        ),
        RawMessage::plain(TexProjectMemberReading, "프로젝트 파일을 여는 중…"),
        RawMessage::plain(
            TexProjectMemberStateChanged,
            "창 상태가 변경되어 파일이 열리지 않았습니다. 탭이 추가되지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectMemberMissing,
            "프로젝트 폴더 또는 파일이 더 이상 존재하지 않습니다. 탭이 추가되지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectMemberUnsafe,
            "이 파일은 프로젝트 내의 안전한 일반 파일이 아닙니다. 탭이 추가되지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectMemberPermission,
            "파일을 읽을 수 없습니다. 권한이 거부되었습니다. 탭이 추가되지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectMemberUnsupported,
            "이 시스템에서는 프로젝트 파일을 안전하게 읽을 수 없습니다. 탭이 추가되지 않았습니다.",
        ),
        RawMessage::plain(
            TexProjectMemberChanged,
            "여는 동안 프로젝트 또는 파일이 변경되었습니다. 탭이 추가되지 않았습니다. 다시 시도하세요.",
        ),
        RawMessage::plain(
            TexProjectMemberFailed,
            "프로젝트 파일을 열 수 없습니다. 탭이 추가되지 않았습니다.",
        ),
    ]
}
