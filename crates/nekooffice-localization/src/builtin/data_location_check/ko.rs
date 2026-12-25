use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        DataLocationSummaryChecking => "데이터 위치 확인 중…",
        DataLocationSummaryIndeterminate => "마이그레이션 상태를 확인할 수 없습니다. 아무것도 변경되지 않았습니다.",
        DataLocationSummaryReconciliationRequired => "마이그레이션이 완료되지 않았을 수 있습니다. 계속하기 전에 조정하세요.",
        DataLocationSummaryConflictCheckRequired => "두 위치가 모두 존재합니다. 마이그레이션 전에 확인하세요.",
        DataLocationSummaryNewLocationNeedsVerification => "제안된 위치가 존재하며 아직 검증이 필요합니다.",
        DataLocationSummaryLegacyLocationNeedsMigrationReview => "레거시 위치에서 제안된 위치로의 마이그레이션을 검토하세요. 지금은 아무것도 복사되지 않습니다.",
        DataLocationSummaryCheckedTargetsAbsent => "확인한 항목을 찾지 못했습니다. 다른 데이터가 여전히 있을 수 있습니다.",
        DataLocationRowConfiguration => "데이터 위치 구성",
        DataLocationRowNekoOffice => "NekoOffice 데이터 위치(XDG_DATA_HOME/nekooffice)",
        DataLocationRowLegacy => "레거시 NekoOffice 데이터 위치(XDG_DATA_HOME/dev.nekowite.app)",
        DataLocationRowMigrationMarker => "대기 중인 마이그레이션 의도 마커(XDG_DATA_HOME/nekooffice.migration)",
        DataLocationCopyReport => "확인 보고서 복사",
        DataLocationCopyPending => "클립보드 복사 요청 중…",
        DataLocationCopyStatusWritten => "보고서가 클립보드에 복사되었습니다.",
        DataLocationCopyStatusRequested => "클립보드 복사가 요청되었습니다. 플랫폼은 클립보드가 이를 수락했는지 확인하지 않습니다.",
        DataLocationCopyErrorClipboardRefused => "클립보드가 복사를 거부했습니다. 보고서가 복사되지 않았습니다.",
        DataLocationCopyErrorTicketExhausted => "메모리 내 티켓이 소진되어 보고서를 복사할 수 없습니다.",
        DataLocationCopyErrorNoReport => "복사할 수 있는 완료된 보고서가 없습니다.",
    }
}
