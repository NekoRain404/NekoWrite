use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(EngineStatusTitle, "엔진 상태"),
        RawMessage::plain(EngineStatusOffice, "Office 엔진"),
        RawMessage::plain(EngineStatusTex, "TeX 엔진"),
        RawMessage::plain(
            EngineStatusWaitingRoot,
            "데이터 폴더가 준비된 후에 엔진 확인을 시작합니다. 그때까지 엔진 기능은 비활성화된 상태로 유지됩니다.",
        ),
        RawMessage::plain(EngineStatusChecking, "번들 엔진 파일을 확인하는 중…"),
        RawMessage::plain(
            EngineStatusPackMatched,
            "엔진 파일이 번들 매니페스트와 일치합니다. 이 빌드에서는 worker 시작 핸드셰이크를 제공하지 않으므로 엔진 기능은 비활성화된 상태로 유지됩니다.",
        ),
        RawMessage::plain(
            EngineStatusMissing,
            "번들 엔진 파일이 없습니다. 전체 NekoOffice 패키지를 다시 설치하세요. 소스 편집은 계속 사용할 수 있습니다.",
        ),
        RawMessage::plain(
            EngineStatusRootUnavailable,
            "번들 엔진 폴더를 열 수 없습니다. 전체 NekoOffice 패키지를 다시 설치한 후 다시 시도하세요.",
        ),
        RawMessage::plain(
            EngineStatusRootUnsafe,
            "번들 엔진 폴더가 안전하지 않은 경로라서 열 수 없습니다. 전체 NekoOffice 패키지를 다시 설치한 후 다시 시도하세요.",
        ),
        RawMessage::plain(
            EngineStatusRootPermission,
            "권한이 거부되어 번들 엔진 폴더를 읽을 수 없습니다. 설치 권한을 확인한 후 다시 시도하세요.",
        ),
        RawMessage::plain(
            EngineStatusRootUnsupported,
            "이 시스템에서는 번들 엔진 폴더를 안전하게 열 수 없습니다. 시스템 및 파일 시스템 지원을 확인하세요. 대체 수단은 시도되지 않았습니다.",
        ),
        RawMessage::plain(
            EngineStatusUnreadable,
            "번들 엔진 파일을 읽을 수 없습니다. 전체 NekoOffice 패키지를 다시 설치한 후 다시 시도하세요.",
        ),
        RawMessage::plain(
            EngineStatusTooLarge,
            "번들 엔진 매니페스트가 지원되는 크기 제한을 초과합니다. 전체 NekoOffice 패키지를 다시 설치하세요.",
        ),
        RawMessage::plain(
            EngineStatusCorrupt,
            "번들 엔진 매니페스트가 손상되었습니다. 전체 NekoOffice 패키지를 다시 설치하세요.",
        ),
        RawMessage::plain(
            EngineStatusIncompatible,
            "번들 엔진이 이 앱 빌드와 일치하지 않습니다. 전체 NekoOffice 패키지를 다시 설치하세요. 엔진 기능은 비활성화된 상태로 유지됩니다.",
        ),
        RawMessage::plain(
            EngineStatusResourceInvalid,
            "번들 엔진 파일이 무결성 검사를 통과하지 못했습니다. 전체 NekoOffice 패키지를 다시 설치하세요. 엔진 기능은 비활성화된 상태로 유지됩니다.",
        ),
        RawMessage::plain(
            EngineStatusCancelled,
            "엔진 확인이 취소되었습니다. 엔진 기능은 비활성화된 상태로 유지됩니다. 준비되면 확인을 다시 시도하세요.",
        ),
        RawMessage::plain(
            EngineStatusStopped,
            "엔진 확인이 완료되기 전에 중지되었습니다. 엔진 기능은 비활성화된 상태로 유지됩니다. 확인을 다시 시도하세요.",
        ),
    ]
}
