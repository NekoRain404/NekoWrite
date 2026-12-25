use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        DataLocationSummaryChecking => "正在檢查資料位置…",
        DataLocationSummaryIndeterminate => "無法判斷遷移狀態。未變更任何內容。",
        DataLocationSummaryReconciliationRequired => "遷移可能尚未完成。請先對帳再繼續。",
        DataLocationSummaryConflictCheckRequired => "兩個位置都存在。進行任何遷移前請先驗證。",
        DataLocationSummaryNewLocationNeedsVerification => "擬議位置存在，仍需驗證。",
        DataLocationSummaryLegacyLocationNeedsMigrationReview => "請檢視從舊位置到擬議位置的遷移。現在不會複製任何內容。",
        DataLocationSummaryCheckedTargetsAbsent => "找不到任何已檢查的項目。其他資料可能仍然存在。",
        DataLocationRowConfiguration => "資料位置設定",
        DataLocationRowNekoOffice => "NekoOffice 資料位置（XDG_DATA_HOME/nekooffice）",
        DataLocationRowLegacy => "舊版 NekoOffice 資料位置（XDG_DATA_HOME/dev.nekowite.app）",
        DataLocationRowMigrationMarker => "待處理遷移意圖標記（XDG_DATA_HOME/nekooffice.migration）",
        DataLocationCopyReport => "複製檢查報告",
        DataLocationCopyPending => "正在要求複製到剪貼簿…",
        DataLocationCopyStatusWritten => "報告已複製到剪貼簿。",
        DataLocationCopyStatusRequested => "已要求複製到剪貼簿；平台不會確認剪貼簿是否已接受。",
        DataLocationCopyErrorClipboardRefused => "剪貼簿拒絕了複製；未複製任何報告。",
        DataLocationCopyErrorTicketExhausted => "記憶體中的票據已耗盡，無法複製報告。",
        DataLocationCopyErrorNoReport => "沒有可複製的已完成報告。",
    }
}
