use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexCopyAction, "另存为副本…"),
        RawMessage::plain(TexCopyPending, "等待选择新文件路径…"),
        RawMessage::plain(TexCopyRunning, "正在保存副本…"),
        RawMessage::plain(
            TexCopySaved,
            "已将此操作开始时源内容的副本保存到所选新文件。此标签页及其保存状态未更改。",
        ),
        RawMessage::plain(TexCopyCancelled, "已取消保存副本；未写入文件。"),
        RawMessage::plain(TexCopyNotCreated, "无法写入副本；未创建新文件。"),
        RawMessage::plain(
            TexCopyUnknown,
            "无法确认副本结果；所选文件可能已存在，也可能不存在。重试前请检查该路径。此标签页未更改。",
        ),
        RawMessage::plain(TexCopyNotStarted, "无法开始保存副本；未写入文件。"),
    ]
}
