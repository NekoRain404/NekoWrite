use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(
            NoteHomeMarkdownNotice,
            "Markdown 源码：新建标签页、打开内存副本，或从磁盘打开 Markdown 文件。保存已打开的磁盘文件会在安全检查后更新该文件；使用“另存为副本”可创建新文件。",
        ),
        RawMessage::plain(
            NoteTemplatesNotice,
            "本切片尚未连接模板（没有保险库或目录）。访问模板页时 Markdown 标签页会保持打开；请从首页新建或打开一个。",
        ),
        RawMessage::plain(NoteOpenMemoryLabel, "打开 Markdown 文件（仅内存）…"),
        RawMessage::plain(NoteOpenPending, "等待选择文件…"),
        RawMessage::plain(NoteOpenCancelled, "未选择文件；未添加标签页。"),
        RawMessage::plain(NoteOpenReading, "正在读取所选文件…"),
        RawMessage::plain(
            NoteNewFailed,
            "无法打开新的内存标签页：内存文档序列已耗尽。",
        ),
        RawMessage::plain(
            NoteOpenedCopyNotice,
            "仅以内存副本方式打开；原文件不会被修改。保存会写入新文件，绝不会覆盖原文件。",
        ),
        RawMessage::plain(
            NoteOpenedDiskNotice,
            "已从原文件打开。保存会在安全检查后写回此文件；使用“另存为副本”可创建新文件。",
        ),
        RawMessage::plain(NoteEditorLabel, "Markdown 源码"),
        RawMessage::plain(NoteEditorPlaceholder, "输入 Markdown 源码…"),
        RawMessage::plain(NoteMemorySourceTitle, "内存源码（未保存）"),
        RawMessage::plain(NoteDocumentSourceTitle, "文档源码"),
        RawMessage::plain(
            NoteEditRejected,
            "编辑被拒绝；源码已恢复为上次接受的内存文本。",
        ),
        RawMessage::plain(NoteRevision, "修订 {revision}"),
        RawMessage::plain(NoteUntitledMd, "未命名 MD"),
        RawMessage::plain(NoteUntitledMdx, "未命名 MDX"),
        RawMessage::plain(
            NoteInputPending,
            "请先完成（Enter）或取消（Esc）输入法组合。",
        ),
        RawMessage::plain(
            NoteOpenTooLargeMemory,
            "所选文件超过 8 MiB 的仅内存上限；未打开标签页。",
        ),
        RawMessage::plain(
            NoteOpenNotMarkdown,
            "所选文件不是 .md 或 .mdx 文件；未打开标签页。",
        ),
        RawMessage::plain(
            NoteOpenInvalidText,
            "所选文件不是有效的 UTF-8 文本；未打开标签页。",
        ),
        RawMessage::plain(NoteOpenUnreadable, "无法读取所选文件；未打开标签页。"),
        RawMessage::plain(
            NoteOpenStateChanged,
            "窗口状态已改变，因此未打开文件；未添加标签页。",
        ),
        RawMessage::plain(
            NoteOpenTicketExhausted,
            "内存票据已耗尽，无法启动文件选择；未打开标签页。",
        ),
        RawMessage::plain(
            NoteOpenSequenceExhausted,
            "无法打开新的内存标签页：内存文档序列已耗尽。",
        ),
        RawMessage::plain(
            NoteDiskDialogUnavailable,
            "文件对话框不可用；未添加标签页。",
        ),
        RawMessage::plain(
            NoteDiskPathInvalid,
            "所选路径不能用作 Markdown 文件；未打开标签页。",
        ),
        RawMessage::plain(
            NoteDiskTooLarge,
            "所选文件超过 8 MiB 的打开上限；未打开标签页。",
        ),
        RawMessage::plain(NoteDiskMissing, "所选文件已不存在；未打开标签页。"),
        RawMessage::plain(
            NoteDiskUnsafe,
            "所选路径不是安全的普通文件；未打开该路径，也未添加标签页。",
        ),
        RawMessage::plain(
            NoteDiskUnsafePath,
            "所选路径包含符号链接；未跟随该链接，也未打开标签页。",
        ),
        RawMessage::plain(
            NoteDiskParentMissing,
            "所选文件所在的文件夹已不存在；未打开标签页。",
        ),
        RawMessage::plain(
            NoteDiskParentNotDirectory,
            "所选文件的父级不是目录；未打开标签页。",
        ),
        RawMessage::plain(
            NoteDiskPermission,
            "无法读取所选文件：权限被拒绝；未打开标签页。",
        ),
        RawMessage::plain(
            NoteDiskUnsupported,
            "此系统无法安全打开所选文件；未尝试回退，也未打开标签页。",
        ),
        RawMessage::plain(
            NoteDiskChanged,
            "读取期间所选文件已更改；未打开标签页。请重新打开以重试。",
        ),
        RawMessage::plain(
            NoteDiskSequenceExhausted,
            "无法打开新的文件标签页：内存文档序列已耗尽。",
        ),
        RawMessage::plain(NoteDiskBusy, "另一个文件操作仍在完成中；未打开标签页。"),
        RawMessage::plain(
            NoteDiskFormatConflict,
            "所选文件已以另一种 Markdown 格式打开；未添加标签页。",
        ),
        RawMessage::plain(
            NoteDiskWorkerPanic,
            "文件打开工作线程意外停止；未添加标签页。",
        ),
    ]
}
