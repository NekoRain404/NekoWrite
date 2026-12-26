use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenWriter, "打开 DOCX/ODT…"),
        RawMessage::plain(WriterOpenPending, "等待选择 DOCX 或 ODT 文件…"),
        RawMessage::plain(WriterOpenReading, "正在读取 DOCX/ODT 预览…"),
        RawMessage::plain(WriterOpenCancelled, "已取消打开；未创建标签页。"),
        RawMessage::plain(WriterOpenUnsupported, "此预览只能打开 .docx 和 .odt 文件。"),
        RawMessage::plain(
            WriterOpenTooLarge,
            "所选文档超过预览大小或归档上限；未创建标签页。",
        ),
        RawMessage::plain(
            WriterOpenInvalid,
            "所选文件不是有效的 DOCX 或 ODT 文档；未创建标签页。",
        ),
        RawMessage::plain(
            WriterOpenPasswordProtected,
            "此预览不支持受密码保护的文档；未创建标签页。",
        ),
        RawMessage::plain(
            WriterOpenStateChanged,
            "窗口已变化，无法打开文档；未创建标签页。",
        ),
        RawMessage::plain(
            WriterOpenExhausted,
            "打开请求序列已耗尽，无法打开文档；未创建标签页。",
        ),
        RawMessage::plain(WriterOpenFailed, "无法准备文档预览；未创建标签页。"),
        RawMessage::plain(
            WriterOpenLimitReached,
            "已达到 Writer 预览上限；请先关闭一个预览标签页。",
        ),
        RawMessage::plain(WriterPreviewBadge, "只读纯文本预览"),
        RawMessage::plain(
            WriterPreviewNotice,
            "只读纯文本预览。不显示格式、表格、图片、页眉页脚、公式、无缓存字段、修订删除内容及隐藏文字。",
        ),
        RawMessage::plain(
            WriterPreviewTruncated,
            "预览已截断为前 262,144 个字符；另存副本仍会写出完整原文件。",
        ),
        RawMessage::plain(WriterCopy, "另存副本…"),
        RawMessage::plain(WriterCopyPending, "等待选择保存位置…"),
        RawMessage::plain(WriterCopyRunning, "正在保存副本…"),
        RawMessage::plain(WriterCopySaved, "已将原文件复制到所选路径。"),
        RawMessage::plain(WriterCopyCancelled, "已取消另存副本；未写入文件。"),
        RawMessage::plain(WriterCopyExists, "所选文件已存在；未覆盖任何内容。"),
        RawMessage::plain(WriterCopyNotCreated, "无法创建副本；未写入任何文件。"),
        RawMessage::plain(
            WriterCopyWrongType,
            "所选文件名必须保留原文件的 .docx 或 .odt 扩展名；未写入任何文件。",
        ),
        RawMessage::plain(
            WriterCopyUnknown,
            "无法确认副本结果；所选文件可能存在，也可能不存在。重试前请检查。",
        ),
        RawMessage::plain(WriterCopyNotStarted, "无法开始另存副本；未写入任何文件。"),
        RawMessage::plain(
            WriterCopyStale,
            "标签页已变化，无法应用副本结果；文件可能已创建，也可能没有。重试前请检查。",
        ),
        RawMessage::plain(WriterCopyBlocked, "另一项操作正在进行时无法另存副本。"),
    ]
}
