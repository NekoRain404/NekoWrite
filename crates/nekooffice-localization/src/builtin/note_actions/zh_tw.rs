use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSaveCopyAction, "將副本另存到新檔案…"),
        RawMessage::plain(NoteSaveCopyPending, "等待選取新檔案路徑…"),
        RawMessage::plain(NoteSaveCopyRunning, "正在儲存副本…"),
        RawMessage::plain(
            NoteCopySaved,
            "已將副本儲存到所選新檔案。此文件及其儲存狀態未變更。",
        ),
        RawMessage::plain(
            NoteCopySavedPromptSingle,
            "已將副本儲存到所選新檔案。此分頁仍有未儲存的變更；請選擇「捨棄變更」以關閉，或選擇「取消」以保留。",
        ),
        RawMessage::plain(
            NoteCopySavedPromptWindow,
            "已將副本儲存到所選新檔案。此分頁仍有未儲存的變更；請選擇「捨棄變更」以繼續關閉，或選擇「取消」以保留。",
        ),
        RawMessage::plain(NoteCopyCancelled, "已取消儲存副本；未寫入檔案。"),
        RawMessage::plain(
            NoteCopyDialogUnavailable,
            "儲存對話方塊無法使用；未寫入檔案。",
        ),
        RawMessage::plain(
            NoteCopyPathInvalid,
            "所選路徑無法作為新檔案使用；未寫入檔案。",
        ),
        RawMessage::plain(
            NoteCopyExtension,
            "所選檔名必須以 .md 或 .mdx 結尾；未寫入檔案。",
        ),
        RawMessage::plain(NoteCopyTooLarge, "筆記超過 8 MiB 的副本上限；未寫入檔案。"),
        RawMessage::plain(NoteCopyTargetExists, "所選檔案已存在；未覆寫任何內容。"),
        RawMessage::plain(
            NoteCopyTargetConflict,
            "所選路徑無法安全地作為新檔案使用；未覆寫或寫入任何內容。",
        ),
        RawMessage::plain(
            NoteCopyParentMissing,
            "所選檔案所在的資料夾已不存在；未寫入檔案。",
        ),
        RawMessage::plain(
            NoteCopyParentNotDirectory,
            "所選檔案的父層不是目錄；未寫入檔案。",
        ),
        RawMessage::plain(
            NoteCopySymlink,
            "所選路徑是符號連結或包含符號連結；未跟隨該連結，也未寫入檔案。",
        ),
        RawMessage::plain(
            NoteCopyPermission,
            "無法寫入所選資料夾：權限遭拒；未寫入檔案。",
        ),
        RawMessage::plain(
            NoteCopyUnsupported,
            "此環境不支援所需的安全僅建立開啟方式；未嘗試退回方案，也未寫入檔案。",
        ),
        RawMessage::plain(
            NoteCopyOsError,
            "由於作業系統錯誤，無法寫入副本；未建立檔案。",
        ),
        RawMessage::plain(
            NoteCopyCancelledPrePublish,
            "在檔案發布前已取消儲存副本；未建立新檔案。",
        ),
        RawMessage::plain(NoteCopyNotPublished, "無法寫入副本；未建立新檔案。"),
        RawMessage::plain(
            NoteCopyUnconfirmed,
            "無法確認副本；所選檔案可能已存在，也可能不存在。重試前請檢查該路徑。",
        ),
        RawMessage::plain(
            NoteCopyStateChanged,
            "由於視窗狀態已改變，副本儲存未啟動；未寫入檔案。",
        ),
        RawMessage::plain(NoteCopyBusy, "另一個副本操作仍在完成中；未寫入檔案。"),
        RawMessage::plain(
            NoteCopyTicketExhausted,
            "無法開始儲存副本，因為記憶體票券已耗盡；未寫入檔案。",
        ),
        RawMessage::plain(
            NoteCopyWorkerPanic,
            "副本工作執行緒意外停止。所選檔案可能已存在，也可能不存在；請檢查該路徑。",
        ),
        RawMessage::plain(NoteUndo, "復原"),
        RawMessage::plain(NoteRedo, "重做"),
        RawMessage::plain(
            NoteHistoryRevisionExhausted,
            "無法變更文字，因為修訂序列已耗盡；歷史記錄未變更。",
        ),
        RawMessage::plain(NoteRenameAction, "重新命名…"),
        RawMessage::plain(NoteRenameInputLabel, "文件標題"),
        RawMessage::plain(NoteRenameConfirm, "儲存標題"),
        RawMessage::plain(NoteRenameEmpty, "請輸入標題；標題未變更。"),
        RawMessage::plain(NoteRenameTooLong, "標題過長；標題未變更。"),
        RawMessage::plain(NoteRenameTabMissing, "該分頁已不再開啟；標題未變更。"),
    ]
}
