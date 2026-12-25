use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexCopyAction, "另存為副本…"),
        RawMessage::plain(TexCopyPending, "等待選取新檔案路徑…"),
        RawMessage::plain(TexCopyRunning, "正在儲存副本…"),
        RawMessage::plain(
            TexCopySaved,
            "已將此操作開始時來源內容的副本儲存到所選新檔案。此分頁及其儲存狀態未變更。",
        ),
        RawMessage::plain(TexCopyCancelled, "已取消儲存副本；未寫入檔案。"),
        RawMessage::plain(TexCopyNotCreated, "無法寫入副本；未建立新檔案。"),
        RawMessage::plain(
            TexCopyUnknown,
            "無法確認副本結果；所選檔案可能已存在，也可能不存在。重試前請檢查該路徑。此分頁未變更。",
        ),
        RawMessage::plain(TexCopyNotStarted, "無法開始儲存副本；未寫入檔案。"),
    ]
}
