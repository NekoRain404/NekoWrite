use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(
            NoteHomeMarkdownNotice,
            "Markdown 原始碼：建立分頁、開啟記憶體副本，或從磁碟開啟 Markdown 檔案。儲存已開啟的磁碟檔案會在安全檢查後更新該檔案；使用「另存為副本」可建立新檔案。",
        ),
        RawMessage::plain(
            NoteTemplatesNotice,
            "本切片尚未連接範本（沒有保險庫或目錄）。造訪範本頁面時 Markdown 分頁會保持開啟；請從首頁新建或開啟一個。",
        ),
        RawMessage::plain(NoteOpenMemoryLabel, "開啟 Markdown 檔案（僅記憶體）…"),
        RawMessage::plain(NoteOpenPending, "等待選取檔案…"),
        RawMessage::plain(NoteOpenCancelled, "未選取檔案；未新增分頁。"),
        RawMessage::plain(NoteOpenReading, "正在讀取所選檔案…"),
        RawMessage::plain(
            NoteNewFailed,
            "無法開啟新的記憶體分頁：記憶體文件序列已耗盡。",
        ),
        RawMessage::plain(
            NoteOpenedCopyNotice,
            "僅以記憶體副本方式開啟；原始檔案不會被修改。儲存會寫入新檔案，絕不會覆寫原始檔案。",
        ),
        RawMessage::plain(
            NoteOpenedDiskNotice,
            "已從原始檔案開啟。儲存會在安全檢查後寫回此檔案；使用「另存為副本」可建立新檔案。",
        ),
        RawMessage::plain(NoteEditorLabel, "Markdown 原始碼"),
        RawMessage::plain(NoteEditorPlaceholder, "輸入 Markdown 原始碼…"),
        RawMessage::plain(NoteMemorySourceTitle, "記憶體原始碼（未儲存）"),
        RawMessage::plain(NoteDocumentSourceTitle, "文件原始碼"),
        RawMessage::plain(
            NoteEditRejected,
            "編輯遭拒；原始碼已還原為上次接受的記憶體文字。",
        ),
        RawMessage::plain(NoteRevision, "修訂 {revision}"),
        RawMessage::plain(NoteUntitledMd, "未命名 MD"),
        RawMessage::plain(NoteUntitledMdx, "未命名 MDX"),
        RawMessage::plain(
            NoteInputPending,
            "請先完成（Enter）或取消（Esc）輸入法組合。",
        ),
        RawMessage::plain(
            NoteOpenTooLargeMemory,
            "所選檔案超過 8 MiB 的僅記憶體上限；未開啟分頁。",
        ),
        RawMessage::plain(
            NoteOpenNotMarkdown,
            "所選檔案不是 .md 或 .mdx 檔案；未開啟分頁。",
        ),
        RawMessage::plain(
            NoteOpenInvalidText,
            "所選檔案不是有效的 UTF-8 文字；未開啟分頁。",
        ),
        RawMessage::plain(NoteOpenUnreadable, "無法讀取所選檔案；未開啟分頁。"),
        RawMessage::plain(
            NoteOpenStateChanged,
            "視窗狀態已改變，因此未開啟檔案；未新增分頁。",
        ),
        RawMessage::plain(
            NoteOpenTicketExhausted,
            "記憶體票券已耗盡，無法啟動檔案選取；未開啟分頁。",
        ),
        RawMessage::plain(
            NoteOpenSequenceExhausted,
            "無法開啟新的記憶體分頁：記憶體文件序列已耗盡。",
        ),
        RawMessage::plain(
            NoteDiskDialogUnavailable,
            "檔案對話方塊無法使用；未新增分頁。",
        ),
        RawMessage::plain(
            NoteDiskPathInvalid,
            "所選路徑無法作為 Markdown 檔案使用；未開啟分頁。",
        ),
        RawMessage::plain(
            NoteDiskTooLarge,
            "所選檔案超過 8 MiB 的開啟上限；未開啟分頁。",
        ),
        RawMessage::plain(NoteDiskMissing, "所選檔案已不存在；未開啟分頁。"),
        RawMessage::plain(
            NoteDiskUnsafe,
            "所選路徑不是安全的一般檔案；未開啟該路徑，也未新增分頁。",
        ),
        RawMessage::plain(
            NoteDiskUnsafePath,
            "所選路徑包含符號連結；未跟隨該連結，也未開啟分頁。",
        ),
        RawMessage::plain(
            NoteDiskParentMissing,
            "所選檔案所在的資料夾已不存在；未開啟分頁。",
        ),
        RawMessage::plain(
            NoteDiskParentNotDirectory,
            "所選檔案的父層不是目錄；未開啟分頁。",
        ),
        RawMessage::plain(
            NoteDiskPermission,
            "無法讀取所選檔案：權限遭拒；未開啟分頁。",
        ),
        RawMessage::plain(
            NoteDiskUnsupported,
            "此系統無法安全開啟所選檔案；未嘗試退回方案，也未開啟分頁。",
        ),
        RawMessage::plain(
            NoteDiskChanged,
            "讀取期間所選檔案已變更；未開啟分頁。請重新開啟以重試。",
        ),
        RawMessage::plain(
            NoteDiskSequenceExhausted,
            "無法開啟新的檔案分頁：記憶體文件序列已耗盡。",
        ),
        RawMessage::plain(NoteDiskBusy, "另一個檔案操作仍在完成中；未開啟分頁。"),
        RawMessage::plain(
            NoteDiskFormatConflict,
            "所選檔案已以另一種 Markdown 格式開啟；未新增分頁。",
        ),
        RawMessage::plain(
            NoteDiskWorkerPanic,
            "檔案開啟工作執行緒意外停止；未新增分頁。",
        ),
    ]
}
