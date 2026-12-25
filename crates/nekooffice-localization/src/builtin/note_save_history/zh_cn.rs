use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        NoteSaveHistoryAction => "保存历史记录…",
        NoteSaveHistoryTitle => "保存历史记录",
        NoteSaveHistoryDescription => "此文件被覆盖前保存的版本。恢复会创建新副本，不会更改当前文件或此标签页。",
        NoteSaveHistoryEmpty => "此文件尚无已保存的版本。",
        NoteSaveHistoryLoading => "正在加载保存历史记录…",
        NoteSaveHistoryUnavailable => "当前数据文件夹无法使用保存历史记录。未更改任何文件。",
        NoteSaveHistoryLoadFailed => "无法加载保存历史记录。请重试。",
        NoteSaveHistoryEarlierPath => "较早路径的历史记录 — 恢复前请确认",
        NoteSaveHistoryConfirm => "这些版本可能属于此路径上的另一个文件。仍要作为副本恢复…",
        NoteSaveHistoryUnreconciled => "未对账 — 为安全保留",
        NoteSaveHistoryProtected => "已保护",
        NoteSaveHistoryRestore => "作为副本恢复…",
        NoteSaveHistoryRestoreConfirm => "仍作为副本恢复…",
        NoteSaveHistoryRestoring => "正在恢复历史版本…",
        NoteSaveHistoryRetry => "重试",
        NoteSaveHistoryTicketExhausted => "无法启动历史操作，因为内存中的票据已耗尽。",
        NoteSaveHistoryVersionRow => "版本 {sequence} · {bytes} 字节 · {captured_at_ms} ms",
        NoteSaveHistoryCurrentDocument => "当前文档",
        NoteSaveHistoryRestoreTargetExists => "该位置已存在文件。请选择新名称；未覆盖任何内容。",
        NoteSaveHistoryRestoreExpired => "此历史版本已不可用；请重新打开保存历史记录。",
        NoteSaveHistoryRestoreIntegrity => "此历史版本未通过完整性检查，未恢复。",
        NoteSaveHistoryRestoreCancelled => "恢复已取消；未创建副本。",
        NoteSaveHistoryRestoreStale => "所选历史版本或文档已更改；未创建副本。",
        NoteSaveHistoryRestoreCreateFailed => "无法创建副本。当前文件和标签页未更改。",
        NoteSaveHistoryRestoreTooLarge => "此历史版本超过当前 8 MB 的副本限制，未恢复。",
        NoteSaveHistoryRestoreDialogFailed => "恢复对话框不可用；未创建副本。",
        NoteSaveHistoryRestoreExtension => "所选文件名必须以 .md 或 .mdx 结尾；未创建副本。",
        NoteSaveHistoryRestorePathInvalid => "所选路径无法用作新文件；未创建副本。",
        NoteSaveHistoryRestoreReadbackMismatch => "副本已在所选位置创建，但其内容与所选历史版本不匹配；因此未打开。副本已保留。",
        NoteSaveHistoryRestoreReadbackUnverified => "副本已在所选位置创建，但无法验证；因此未打开。副本已保留。",
        NoteSaveHistoryRestoreOpenFailed => "副本已在所选位置创建，但无法在新标签页中打开。副本已保留。当前文件和标签页未更改。",
        NoteSaveHistoryRestoreBusy => "另一个文件操作仍在完成中；未创建副本。",
    }
}
