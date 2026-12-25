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
        RawMessage::plain(TexSaveBound, "没有未保存的更改。"),
        RawMessage::plain(TexSaveBlocked, "另一项操作正在进行时无法保存。"),
        RawMessage::plain(TexSaveNotStarted, "无法开始保存；未写入文件。"),
        RawMessage::plain(
            TexSaveStale,
            "标签页已变化，无法应用保存结果；所选文件可能已创建，也可能没有。重试前请检查。",
        ),
        RawMessage::plain(TexSaveBoundAction, "保存"),
        RawMessage::plain(TexSaveReplaced, "已保存到文件。"),
        RawMessage::plain(TexSaveReplaceCancelled, "已取消保存；未覆盖任何内容。"),
        RawMessage::plain(
            TexSaveReplaceUnknown,
            "无法确认保存结果；文件可能已被替换，也可能没有。由于结果未知，保存和关闭已被阻止。",
        ),
        RawMessage::plain(TexSaveReplaceNotStarted, "无法开始保存；未覆盖任何内容。"),
        RawMessage::plain(
            TexSaveReplaceStale,
            "标签页已变化，无法应用保存结果；文件可能已被替换，也可能没有。重试前请检查。",
        ),
        RawMessage::plain(
            TexSaveReplacedStale,
            "文件已被替换，但在应用保存结果前标签页已变化；此标签页未标记为已保存。",
        ),
        RawMessage::plain(
            TexSaveNoBaseline,
            "此文件无法保存，因为无法获得经过验证的基线；未覆盖任何内容。",
        ),
        RawMessage::plain(
            TexSaveChanged,
            "文件自上次保存后已在磁盘上发生变化；未覆盖任何内容。你的编辑仍未保存。",
        ),
        RawMessage::plain(
            TexSaveMissing,
            "已保存的文件或其文件夹已不存在；未覆盖任何内容。你的编辑仍未保存。",
        ),
        RawMessage::plain(
            TexSaveUnsafe,
            "已保存的文件或其文件夹不适合安全替换；未覆盖任何内容。你的编辑仍未保存。",
        ),
        RawMessage::plain(
            TexSavePermission,
            "无法覆盖文件：权限被拒绝；未覆盖任何内容。你的编辑仍未保存。",
        ),
        RawMessage::plain(
            TexSaveReplaceFailed,
            "由于操作系统错误，无法覆盖文件；未覆盖任何内容。你的编辑仍未保存。",
        ),
        RawMessage::plain(
            TexSaveTooLarge,
            "文档超过 8 MiB 的保存上限；未覆盖任何内容。",
        ),
    ]
}
