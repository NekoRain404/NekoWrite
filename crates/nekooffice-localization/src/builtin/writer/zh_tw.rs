use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenWriter, "開啟 DOCX/ODT…"),
        RawMessage::plain(WriterOpenPending, "等待選擇 DOCX 或 ODT 檔案…"),
        RawMessage::plain(WriterOpenReading, "正在讀取 DOCX/ODT 預覽…"),
        RawMessage::plain(WriterOpenCancelled, "已取消開啟；未建立分頁。"),
        RawMessage::plain(WriterOpenUnsupported, "此預覽只能開啟 .docx 和 .odt 檔案。"),
        RawMessage::plain(
            WriterOpenTooLarge,
            "所選文件超過預覽大小或封存上限；未建立分頁。",
        ),
        RawMessage::plain(
            WriterOpenInvalid,
            "所選檔案不是有效的 DOCX 或 ODT 文件；未建立分頁。",
        ),
        RawMessage::plain(
            WriterOpenPasswordProtected,
            "此預覽不支援受密碼保護的文件；未建立分頁。",
        ),
        RawMessage::plain(
            WriterOpenStateChanged,
            "視窗已變更，無法開啟文件；未建立分頁。",
        ),
        RawMessage::plain(
            WriterOpenExhausted,
            "開啟請求序列已耗盡，無法開啟文件；未建立分頁。",
        ),
        RawMessage::plain(WriterOpenFailed, "無法準備文件預覽；未建立分頁。"),
        RawMessage::plain(
            WriterOpenLimitReached,
            "已達到 Writer 預覽上限；請先關閉一個預覽分頁。",
        ),
        RawMessage::plain(WriterPreviewBadge, "唯讀純文字預覽"),
        RawMessage::plain(
            WriterPreviewNotice,
            "唯讀純文字預覽。不顯示格式、表格、圖片、頁首頁尾、公式、無快取欄位、修訂刪除內容及隱藏文字。",
        ),
        RawMessage::plain(
            WriterPreviewTruncated,
            "預覽已截斷為前 262,144 個字元；另存副本仍會寫出完整原檔案。",
        ),
        RawMessage::plain(WriterCopy, "另存副本…"),
        RawMessage::plain(WriterCopyPending, "等待選擇儲存位置…"),
        RawMessage::plain(WriterCopyRunning, "正在儲存副本…"),
        RawMessage::plain(WriterCopySaved, "已將原檔案複製到所選路徑。"),
        RawMessage::plain(WriterCopyCancelled, "已取消另存副本；未寫入檔案。"),
        RawMessage::plain(WriterCopyExists, "所選檔案已存在；未覆寫任何內容。"),
        RawMessage::plain(WriterCopyNotCreated, "無法建立副本；未寫入任何檔案。"),
        RawMessage::plain(
            WriterCopyWrongType,
            "所選檔案名稱必須保留原檔案的 .docx 或 .odt 副檔名；未寫入任何檔案。",
        ),
        RawMessage::plain(
            WriterCopyUnknown,
            "無法確認副本結果；所選檔案可能存在，也可能不存在。重試前請先檢查。",
        ),
        RawMessage::plain(WriterCopyNotStarted, "無法開始另存副本；未寫入任何檔案。"),
        RawMessage::plain(
            WriterCopyStale,
            "分頁已變更，無法套用副本結果；檔案可能已建立，也可能沒有。重試前請檢查。",
        ),
        RawMessage::plain(WriterCopyBlocked, "另一項操作進行中時無法另存副本。"),
    ]
}
