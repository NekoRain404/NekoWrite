use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(MigrationIntentAction, "記錄遷移意圖…"),
        RawMessage::plain(MigrationIntentConfirmTitle, "記錄遷移意圖"),
        RawMessage::plain(
            MigrationIntentConfirmNote,
            "此操作僅建立待處理遷移意圖標記。不會複製任何資料，也不會驗證、選取或遷移任何資料夾。",
        ),
        RawMessage::plain(MigrationIntentTargetLabel, "擬議位置（不存在）"),
        RawMessage::plain(
            MigrationIntentMarkerLabel,
            "待處理遷移意圖標記（不存在；將建立）",
        ),
        RawMessage::plain(
            MigrationIntentImpact,
            "只會建立待處理遷移意圖標記。不會複製任何遷移資料；不會驗證、選取或變更任何資料夾；不會開啟任何設定、文件或服務。",
        ),
        RawMessage::plain(MigrationIntentConfirmAction, "記錄意圖"),
        RawMessage::plain(MigrationIntentRunningTitle, "正在記錄遷移意圖"),
        RawMessage::plain(MigrationIntentRunningMessage, "正在建立待處理遷移意圖標記…"),
        RawMessage::plain(
            MigrationIntentRunningCancelRequested,
            "已要求取消；正在等待意圖操作停止…",
        ),
        RawMessage::plain(MigrationIntentOutcomeRecorded, "遷移意圖已記錄"),
        RawMessage::plain(MigrationIntentOutcomeAlreadyRecorded, "遷移意圖已有記錄"),
        RawMessage::plain(MigrationIntentOutcomeNotConfirmed, "遷移意圖未確認"),
        RawMessage::plain(MigrationIntentOutcomeNotRecorded, "遷移意圖未記錄"),
        RawMessage::plain(LegacyPreviewTitle, "舊資料夾預覽（唯讀）"),
        RawMessage::plain(
            LegacyPreviewNote,
            "唯讀列出舊資料夾中的頂層項目。不會讀取檔案內容。",
        ),
        RawMessage::plain(
            LegacyPreviewBoundary,
            "不會複製、建立、修改或遷移任何項目或檔案內容；檔案系統存取時間中繼資料仍可能更新。",
        ),
        RawMessage::plain(
            LegacyPreviewRunningMessage,
            "正在列出頂層項目（唯讀）。不會讀取檔案內容。",
        ),
        RawMessage::plain(LegacyPreviewEmpty, "找不到頂層項目。"),
        RawMessage::plain(
            LegacyPreviewTruncated,
            "已截斷：僅顯示有限的頂層項目前綴。可能有更多項目。",
        ),
        RawMessage::plain(LegacyPreviewSymlinkNote, "符號連結項目會列出，但不會跟隨。"),
        RawMessage::plain(
            LegacyPreviewSpecialNote,
            "特殊項目僅依中繼資料列出；不會開啟或讀取。",
        ),
        RawMessage::plain(
            LegacyPreviewSizeOverflow,
            "列出的一般檔案大小總計過大，無法安全顯示。",
        ),
        RawMessage::plain(LegacyPreviewCount, "列出的頂層項目：{count}"),
        RawMessage::plain(
            LegacyPreviewCountTruncated,
            "列出的頂層項目：{count}（已截斷；可能有更多項目）",
        ),
        RawMessage::plain(
            LegacyPreviewTypes,
            "列出的類型：目錄 {directories}、一般檔案 {regular_files}、符號連結 {symlinks}、FIFO {fifos}、通訊端 {sockets}、區塊裝置 {block_devices}、字元裝置 {character_devices}、未知 {unknown}",
        ),
        RawMessage::plain(
            LegacyPreviewSize,
            "列出的一般檔案大小（僅中繼資料；不讀取內容）：{bytes} 位元組",
        ),
        RawMessage::plain(
            LegacyPreviewSizePartial,
            "列出的一般檔案大小（僅中繼資料；不讀取內容；部分）：{bytes} 位元組",
        ),
        RawMessage::plain(LegacyPreviewEntryKindDirectory, "目錄"),
        RawMessage::plain(LegacyPreviewEntryKindRegularFile, "一般檔案"),
        RawMessage::plain(LegacyPreviewEntryKindSymlink, "符號連結（未跟隨）"),
        RawMessage::plain(LegacyPreviewEntryKindFifo, "FIFO（未開啟）"),
        RawMessage::plain(LegacyPreviewEntryKindSocket, "通訊端（未開啟）"),
        RawMessage::plain(LegacyPreviewEntryKindBlockDevice, "區塊裝置（未開啟）"),
        RawMessage::plain(LegacyPreviewEntryKindCharacterDevice, "字元裝置（未開啟）"),
        RawMessage::plain(LegacyPreviewEntryKindUnknown, "未知類型（未開啟）"),
        RawMessage::plain(
            LegacyPreviewEntrySize,
            "大小：{bytes} 位元組（僅中繼資料；不讀取內容）",
        ),
        RawMessage::plain(LegacyPreviewEntrySizeNotShown, "大小：未顯示"),
        RawMessage::plain(ReconciliationTitle, "待處理遷移意圖（唯讀）"),
        RawMessage::plain(
            ReconciliationNote,
            "對待處理遷移意圖標記進行唯讀檢視。不會遷移、驗證、覆寫或刪除任何內容。",
        ),
        RawMessage::plain(ReconciliationCurrentSourceLabel, "目前舊位置（未驗證）"),
        RawMessage::plain(ReconciliationCurrentTargetLabel, "目前擬議位置"),
        RawMessage::plain(ReconciliationMarkerLabel, "待處理遷移意圖標記"),
        RawMessage::plain(
            ReconciliationRunningMessage,
            "正在讀取待處理遷移意圖標記（唯讀）…",
        ),
        RawMessage::plain(ReconciliationRecordSourceLabel, "已記錄的舊來源"),
        RawMessage::plain(ReconciliationRecordTargetLabel, "已記錄的擬議目標"),
        RawMessage::plain(ReconciliationRecordFormat, "記錄格式：{format}"),
        RawMessage::plain(ReconciliationRecordConfirmation, "確認版本：{version}"),
        RawMessage::plain(ReconciliationCopyReview, "複製檢視報告"),
        RawMessage::plain(StartupLegacyFolderUnverified, "舊資料夾（未驗證）"),
        RawMessage::plain(
            StartupRunningNoteWrite,
            "關閉將返回首頁；已開始的寫入不會中斷，延遲的結果會被捨棄。",
        ),
        RawMessage::plain(
            StartupRunningNoteRead,
            "關閉將返回首頁；已開始的讀取不會中斷，延遲的結果會被捨棄。",
        ),
    ]
}
