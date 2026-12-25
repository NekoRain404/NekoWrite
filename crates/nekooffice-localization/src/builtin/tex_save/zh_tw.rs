use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexSave, "儲存…"),
        RawMessage::plain(TexSavePending, "等待選取儲存位置…"),
        RawMessage::plain(TexSaveRunning, "正在儲存…"),
        RawMessage::plain(TexSaveSaved, "已儲存到所選檔案。"),
        RawMessage::plain(
            TexSaveStillDirty,
            "已儲存擷取的版本；之後的新編輯仍未儲存。",
        ),
        RawMessage::plain(TexSaveCancelled, "已取消儲存；未寫入檔案。"),
        RawMessage::plain(TexSaveExists, "所選檔案已存在；未覆寫任何內容。"),
        RawMessage::plain(TexSaveNotCreated, "無法儲存檔案；未寫入任何檔案。"),
        RawMessage::plain(TexSaveNotTex, "所選檔案名稱必須以 .tex 結尾；未寫入檔案。"),
        RawMessage::plain(
            TexSaveUnknown,
            "無法確認儲存結果；所選檔案可能已建立，也可能沒有。由於結果未知，儲存與關閉已被阻止。",
        ),
        RawMessage::plain(TexSaveBound, "沒有未儲存的變更。"),
        RawMessage::plain(TexSaveBlocked, "另一項作業正在進行時無法儲存。"),
        RawMessage::plain(TexSaveNotStarted, "無法開始儲存；未寫入檔案。"),
        RawMessage::plain(
            TexSaveStale,
            "分頁已變更，無法套用儲存結果；所選檔案可能已建立，也可能沒有。重試前請檢查。",
        ),
        RawMessage::plain(TexSaveBoundAction, "儲存"),
        RawMessage::plain(TexSaveReplaced, "已儲存到檔案。"),
        RawMessage::plain(TexSaveReplaceCancelled, "已取消儲存；未覆寫任何內容。"),
        RawMessage::plain(
            TexSaveReplaceUnknown,
            "無法確認儲存結果；檔案可能已被替換，也可能沒有。由於結果未知，儲存與關閉已被阻止。",
        ),
        RawMessage::plain(TexSaveReplaceNotStarted, "無法開始儲存；未覆寫任何內容。"),
        RawMessage::plain(
            TexSaveReplaceStale,
            "分頁已變更，無法套用儲存結果；檔案可能已被替換，也可能沒有。重試前請檢查。",
        ),
        RawMessage::plain(
            TexSaveReplacedStale,
            "檔案已被替換，但在套用儲存結果前分頁已變更；此分頁未標記為已儲存。",
        ),
        RawMessage::plain(
            TexSaveNoBaseline,
            "此檔案無法儲存，因為無法取得經過驗證的基準；未覆寫任何內容。",
        ),
        RawMessage::plain(
            TexSaveChanged,
            "檔案自上次儲存後已在磁碟上變更；未覆寫任何內容。你的編輯仍未儲存。",
        ),
        RawMessage::plain(
            TexSaveMissing,
            "已儲存的檔案或其資料夾已不存在；未覆寫任何內容。你的編輯仍未儲存。",
        ),
        RawMessage::plain(
            TexSaveUnsafe,
            "已儲存的檔案或其資料夾不適合安全替換；未覆寫任何內容。你的編輯仍未儲存。",
        ),
        RawMessage::plain(
            TexSavePermission,
            "無法覆寫檔案：權限遭拒；未覆寫任何內容。你的編輯仍未儲存。",
        ),
        RawMessage::plain(
            TexSaveReplaceFailed,
            "由於作業系統錯誤，無法覆寫檔案；未覆寫任何內容。你的編輯仍未儲存。",
        ),
        RawMessage::plain(
            TexSaveTooLarge,
            "文件超過 8 MiB 的儲存上限；未覆寫任何內容。",
        ),
    ]
}
