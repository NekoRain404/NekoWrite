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
        RawMessage::plain(TexSaveBound, "此檔案已建立；本切片不提供後續儲存。"),
        RawMessage::plain(TexSaveBlocked, "另一項作業正在進行時無法儲存。"),
        RawMessage::plain(TexSaveNotStarted, "無法開始儲存；未寫入檔案。"),
        RawMessage::plain(
            TexSaveStale,
            "分頁已變更，無法套用儲存結果；所選檔案可能已建立，也可能沒有。重試前請檢查。",
        ),
    ]
}
