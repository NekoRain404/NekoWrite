use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexSave, "保存…"),
        RawMessage::plain(TexSavePending, "等待选择保存位置…"),
        RawMessage::plain(TexSaveRunning, "正在保存…"),
        RawMessage::plain(TexSaveSaved, "已保存到所选文件。"),
        RawMessage::plain(
            TexSaveStillDirty,
            "已保存捕获的版本；之后的新编辑仍未保存。",
        ),
        RawMessage::plain(TexSaveCancelled, "已取消保存；未写入文件。"),
        RawMessage::plain(TexSaveExists, "所选文件已存在；未覆盖任何内容。"),
        RawMessage::plain(TexSaveNotCreated, "无法保存文件；未写入任何文件。"),
        RawMessage::plain(TexSaveNotTex, "所选文件名必须以 .tex 结尾；未写入文件。"),
        RawMessage::plain(
            TexSaveUnknown,
            "无法确认保存结果；所选文件可能已创建，也可能没有。由于结果未知，保存和关闭已被阻止。",
        ),
        RawMessage::plain(TexSaveBound, "此文件已创建；本切片不提供后续保存。"),
        RawMessage::plain(TexSaveBlocked, "另一项操作正在进行时无法保存。"),
        RawMessage::plain(TexSaveNotStarted, "无法开始保存；未写入文件。"),
        RawMessage::plain(
            TexSaveStale,
            "标签页已变化，无法应用保存结果；所选文件可能已创建，也可能没有。重试前请检查。",
        ),
    ]
}
