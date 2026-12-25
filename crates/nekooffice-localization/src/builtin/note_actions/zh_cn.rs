use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSaveCopyAction, "将副本另存到新文件…"),
        RawMessage::plain(NoteSaveCopyPending, "等待选择新文件路径…"),
        RawMessage::plain(NoteSaveCopyRunning, "正在保存副本…"),
        RawMessage::plain(
            NoteCopySaved,
            "已将副本保存到所选新文件。此文档及其保存状态未更改。",
        ),
        RawMessage::plain(
            NoteCopySavedPromptSingle,
            "已将副本保存到所选新文件。此标签页仍有未保存的更改；请选择“放弃更改”以关闭，或选择“取消”以保留。",
        ),
        RawMessage::plain(
            NoteCopySavedPromptWindow,
            "已将副本保存到所选新文件。此标签页仍有未保存的更改；请选择“放弃更改”以继续关闭，或选择“取消”以保留。",
        ),
        RawMessage::plain(NoteCopyCancelled, "已取消保存副本；未写入文件。"),
        RawMessage::plain(NoteCopyDialogUnavailable, "保存对话框不可用；未写入文件。"),
        RawMessage::plain(NoteCopyPathInvalid, "所选路径不能用作新文件；未写入文件。"),
        RawMessage::plain(
            NoteCopyExtension,
            "所选文件名必须以 .md 或 .mdx 结尾；未写入文件。",
        ),
        RawMessage::plain(NoteCopyTooLarge, "笔记超过 8 MiB 的副本上限；未写入文件。"),
        RawMessage::plain(NoteCopyTargetExists, "所选文件已存在；未覆盖任何内容。"),
        RawMessage::plain(
            NoteCopyTargetConflict,
            "所选路径无法安全地用作新文件；未覆盖或写入任何内容。",
        ),
        RawMessage::plain(
            NoteCopyParentMissing,
            "所选文件所在的文件夹已不存在；未写入文件。",
        ),
        RawMessage::plain(
            NoteCopyParentNotDirectory,
            "所选文件的父级不是目录；未写入文件。",
        ),
        RawMessage::plain(
            NoteCopySymlink,
            "所选路径是符号链接或包含符号链接；未跟随该链接，也未写入文件。",
        ),
        RawMessage::plain(
            NoteCopyPermission,
            "无法写入所选文件夹：权限被拒绝；未写入文件。",
        ),
        RawMessage::plain(
            NoteCopyUnsupported,
            "此环境不支持所需的安全仅创建打开方式；未尝试回退，也未写入文件。",
        ),
        RawMessage::plain(
            NoteCopyOsError,
            "由于操作系统错误，无法写入副本；未创建文件。",
        ),
        RawMessage::plain(
            NoteCopyCancelledPrePublish,
            "在文件发布前已取消保存副本；未创建新文件。",
        ),
        RawMessage::plain(NoteCopyNotPublished, "无法写入副本；未创建新文件。"),
        RawMessage::plain(
            NoteCopyUnconfirmed,
            "无法确认副本；所选文件可能已存在，也可能不存在。重试前请检查该路径。",
        ),
        RawMessage::plain(
            NoteCopyStateChanged,
            "由于窗口状态已更改，副本保存未启动；未写入文件。",
        ),
        RawMessage::plain(NoteCopyBusy, "另一个副本操作仍在完成中；未写入文件。"),
        RawMessage::plain(
            NoteCopyTicketExhausted,
            "无法开始保存副本，因为内存票据已耗尽；未写入文件。",
        ),
        RawMessage::plain(
            NoteCopyWorkerPanic,
            "副本工作线程意外停止。所选文件可能已存在，也可能不存在；请检查该路径。",
        ),
        RawMessage::plain(NoteUndo, "撤销"),
        RawMessage::plain(NoteRedo, "重做"),
        RawMessage::plain(
            NoteHistoryRevisionExhausted,
            "无法更改文本，因为修订序列已耗尽；历史记录未更改。",
        ),
        RawMessage::plain(NoteRenameAction, "重命名…"),
        RawMessage::plain(NoteRenameInputLabel, "文档标题"),
        RawMessage::plain(NoteRenameConfirm, "保存标题"),
        RawMessage::plain(NoteRenameEmpty, "请输入标题；标题未更改。"),
        RawMessage::plain(NoteRenameTooLong, "标题过长；标题未更改。"),
        RawMessage::plain(NoteRenameTabMissing, "该标签页已不再打开；标题未更改。"),
    ]
}
