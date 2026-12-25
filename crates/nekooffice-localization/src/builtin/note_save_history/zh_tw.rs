use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        NoteSaveHistoryAction => "儲存歷史記錄…",
        NoteSaveHistoryTitle => "儲存歷史記錄",
        NoteSaveHistoryDescription => "此檔案被覆寫前儲存的版本。還原會建立新副本，不會變更目前檔案或此分頁。",
        NoteSaveHistoryEmpty => "此檔案尚無已儲存的版本。",
        NoteSaveHistoryLoading => "正在載入儲存歷史記錄…",
        NoteSaveHistoryUnavailable => "目前資料資料夾無法使用儲存歷史記錄。未變更任何檔案。",
        NoteSaveHistoryLoadFailed => "無法載入儲存歷史記錄。請重試。",
        NoteSaveHistoryEarlierPath => "較早路徑的歷史記錄 — 還原前請確認",
        NoteSaveHistoryConfirm => "這些版本可能屬於此路徑上的另一個檔案。仍要作為副本還原…",
        NoteSaveHistoryUnreconciled => "未對帳 — 為安全保留",
        NoteSaveHistoryProtected => "已保護",
        NoteSaveHistoryRestore => "作為副本還原…",
        NoteSaveHistoryRestoreConfirm => "仍作為副本還原…",
        NoteSaveHistoryRestoring => "正在還原歷史版本…",
        NoteSaveHistoryRetry => "重試",
        NoteSaveHistoryTicketExhausted => "無法啟動歷史操作，因為記憶體中的票據已耗盡。",
        NoteSaveHistoryVersionRow => "版本 {sequence} · {bytes} 位元組 · {captured_at_ms} ms",
        NoteSaveHistoryCurrentDocument => "目前文件",
        NoteSaveHistoryRestoreTargetExists => "該位置已存在檔案。請選擇新名稱；未覆寫任何內容。",
        NoteSaveHistoryRestoreExpired => "此歷史版本已無法使用；請重新開啟儲存歷史記錄。",
        NoteSaveHistoryRestoreIntegrity => "此歷史版本未通過完整性檢查，未還原。",
        NoteSaveHistoryRestoreCancelled => "還原已取消；未建立副本。",
        NoteSaveHistoryRestoreStale => "所選歷史版本或文件已變更；未建立副本。",
        NoteSaveHistoryRestoreCreateFailed => "無法建立副本。目前檔案和分頁未變更。",
        NoteSaveHistoryRestoreTooLarge => "此歷史版本超過目前 8 MB 的副本限制，未還原。",
        NoteSaveHistoryRestoreDialogFailed => "還原對話方塊無法使用；未建立副本。",
        NoteSaveHistoryRestoreExtension => "所選檔案名稱必須以 .md 或 .mdx 結尾；未建立副本。",
        NoteSaveHistoryRestorePathInvalid => "所選路徑無法用作新檔案；未建立副本。",
        NoteSaveHistoryRestoreReadbackMismatch => "副本已在所選位置建立，但其內容與所選歷史版本不符；因此未開啟。副本已保留。",
        NoteSaveHistoryRestoreReadbackUnverified => "副本已在所選位置建立，但無法驗證；因此未開啟。副本已保留。",
        NoteSaveHistoryRestoreOpenFailed => "副本已在所選位置建立，但無法在新分頁中開啟。副本已保留。目前檔案和分頁未變更。",
        NoteSaveHistoryRestoreBusy => "另一個檔案操作仍在完成中；未建立副本。",
    }
}
